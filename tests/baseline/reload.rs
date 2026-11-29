//! Reload equivalence: a reload re-reads the sources retained at load, in the original order,
//! and stages exactly what a fresh load of the same files would produce.
//!
//! Two behaviours are pinned as they are today and are expected to change deliberately
//! (see the `quirk_` tests).

use crate::harness::{Failure, Fixture, Formats, Reload, int, load_dir, table};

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

/// Quirk: only files that existed at load are re-read, so a profile file created afterwards
/// is ignored until the next full load, although a fresh load would read it (aquifer#17).
#[test]
fn quirk_a_profile_file_created_after_load_is_ignored_by_reload() {
    let fixture = Fixture::with(&[("application.toml", BASE)]);

    let reload = Reload::open(&fixture, &["dev"]);
    fixture.write("application-dev.toml", DEV);

    let fresh = load_dir(&fixture, Formats::Toml, None, &["dev"]).expect("fresh load");

    assert_eq!(reload.stage(), Ok(None), "reload ignores the new file");
    assert_eq!(
        fresh.at("app"),
        table(&[("x", int(2)), ("y", int(1))]),
        "a fresh load reads it"
    );
}

/// Quirk: a file that existed at load is required on every reload, so deleting it fails each
/// reload (the live value is kept), although a fresh load would skip it (aquifer#18).
#[test]
fn quirk_deleting_a_loaded_file_fails_every_reload() {
    let fixture = Fixture::with(&[("application.toml", BASE), ("application-dev.toml", DEV)]);

    let reload = Reload::open(&fixture, &["dev"]);
    fixture.remove("application-dev.toml");

    let fresh = load_dir(&fixture, Formats::Toml, None, &["dev"]).expect("fresh load");

    assert_eq!(reload.stage(), Err(Failure::Io), "reload fails");
    assert_eq!(reload.commit(), Err(Failure::Io), "and keeps failing");
    assert_eq!(
        reload.live(),
        table(&[("x", int(2)), ("y", int(1))]),
        "the live value is kept"
    );
    assert_eq!(
        fresh.at("app"),
        table(&[("x", int(1)), ("y", int(1))]),
        "a fresh load skips it"
    );
}
