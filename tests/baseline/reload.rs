//! Reload equivalence: a reload repeats the load's file search, with the profile selection
//! frozen at load, and stages exactly what a fresh load would produce.

use crate::harness::{Failure, Fixture, Formats, Reload, int, load_dir, load_exact, table};

const BASE: &str = "[app]\nx = 1\ny = 1\n";
const DEV: &str = "[app]\nx = 2\n";

#[test]
fn unchanged_sources_stage_nothing() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &[]);

    assert_eq!(reload.stage(), Ok(None));
}

#[test]
fn an_edited_source_stages_what_a_fresh_load_reads() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &[]);
    fixture.write("application.toml", "[app]\nx = 5\ny = 6\n");

    let fresh = load_dir(&fixture, Formats::Toml, None, &[]).expect("fresh load");

    assert_eq!(reload.stage(), Ok(Some(fresh.at("app"))));
    assert_eq!(fresh.at("app"), table(&[("x", int(5)), ("y", int(6))]));
}

#[test]
fn committing_a_reload_publishes_the_staged_value() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &[]);
    fixture.write("application.toml", "[app]\nx = 5\ny = 6\n");

    assert_eq!(
        reload.live(),
        table(&[("x", int(1)), ("y", int(1))]),
        "before commit"
    );

    reload.commit().expect("commit the reload");

    assert_eq!(
        reload.live(),
        table(&[("x", int(5)), ("y", int(6))]),
        "after commit"
    );
    assert_eq!(
        reload.stage(),
        Ok(None),
        "a second reload has nothing to stage"
    );
}

#[test]
fn an_edited_base_stays_under_an_active_profile() {
    let fixture = Fixture::with(&[("application.toml", BASE), ("application-dev.toml", DEV)]);

    let reload = Reload::open(&fixture, &["dev"]);
    fixture.write("application.toml", "[app]\nx = 5\ny = 5\n");

    let fresh = load_dir(&fixture, Formats::Toml, None, &["dev"]).expect("fresh load");

    assert_eq!(
        reload.stage(),
        Ok(Some(table(&[("x", int(2)), ("y", int(5))])))
    );
    assert_eq!(fresh.at("app"), table(&[("x", int(2)), ("y", int(5))]));
}

#[test]
fn a_profile_file_created_after_load_is_read_by_reload() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &["dev"]);
    fixture.write("application-dev.toml", DEV);

    let fresh = load_dir(&fixture, Formats::Toml, None, &["dev"]).expect("fresh load");

    assert_eq!(reload.stage(), Ok(Some(fresh.at("app"))));
    assert_eq!(fresh.at("app"), table(&[("x", int(2)), ("y", int(1))]));

    assert_eq!(reload.commit(), Ok(()));
    assert_eq!(
        reload.sources(),
        ["application.toml", "application-dev.toml"]
    );
}

#[test]
fn a_deleted_profile_file_is_skipped_by_reload() {
    let fixture = Fixture::with(&[("application.toml", BASE), ("application-dev.toml", DEV)]);

    let reload = Reload::open(&fixture, &["dev"]);
    fixture.remove("application-dev.toml");

    let fresh = load_dir(&fixture, Formats::Toml, None, &["dev"]).expect("fresh load");

    assert_eq!(reload.stage(), Ok(Some(fresh.at("app"))));
    assert_eq!(fresh.at("app"), table(&[("x", int(1)), ("y", int(1))]));

    assert_eq!(reload.commit(), Ok(()));
    assert_eq!(reload.live(), fresh.at("app"));
    assert_eq!(reload.sources(), ["application.toml"]);
}

#[test]
fn a_new_file_that_changes_no_value_still_commits_as_a_source() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &["dev"]);
    fixture.write("application-dev.toml", "");

    assert_eq!(reload.stage(), Ok(None), "no value changes");
    assert_eq!(reload.commit(), Ok(()));
    assert_eq!(
        reload.sources(),
        ["application.toml", "application-dev.toml"]
    );
}

#[test]
fn a_profile_selected_by_name_only_is_read_once_its_file_exists() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &["dev", "eu"]);
    fixture.write("application-eu.toml", "[app]\ny = 3\n");
    fixture.write("application-dev.toml", "[app]\ny = 2\n");

    assert_eq!(
        reload.stage(),
        Ok(Some(table(&[("x", int(1)), ("y", int(3))]))),
        "the later profile still wins, whatever order the files appeared in"
    );
}

#[test]
fn a_sibling_created_after_an_exact_load_is_read_by_reload() {
    let fixture = Fixture::with(&[("custom.toml", BASE)]);

    let reload = Reload::open_exact(&fixture, "custom.toml", &["dev"]);
    fixture.write("custom-dev.toml", DEV);

    let fresh = load_exact(&fixture, "custom.toml", &["dev"]).expect("fresh load");

    assert_eq!(reload.stage(), Ok(Some(fresh.at("app"))));
    assert_eq!(fresh.at("app"), table(&[("x", int(2)), ("y", int(1))]));
}

#[test]
fn a_deleted_exact_base_fails_every_reload_and_keeps_the_live_value() {
    let fixture = Fixture::with(&[("custom.toml", BASE)]);

    let reload = Reload::open_exact(&fixture, "custom.toml", &[]);
    fixture.remove("custom.toml");

    assert_eq!(reload.stage(), Err(Failure::Io), "the base stays required");
    assert_eq!(reload.commit(), Err(Failure::Io));
    assert_eq!(reload.live(), table(&[("x", int(1)), ("y", int(1))]));
    assert_eq!(
        load_exact(&fixture, "custom.toml", &[]),
        Err(Failure::Io),
        "as a fresh load fails"
    );
}

#[test]
fn a_reload_of_an_in_memory_document_keeps_it() {
    let reload = Reload::in_memory(BASE);

    assert_eq!(reload.stage(), Ok(None));
    assert_eq!(reload.commit(), Ok(()));
    assert_eq!(reload.live(), table(&[("x", int(1)), ("y", int(1))]));
}
