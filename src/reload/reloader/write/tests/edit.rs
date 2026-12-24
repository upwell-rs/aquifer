//! The edit transaction over a TOML file: publishing, rejection, staleness, conflicts,
//! secrets, templates and shadowing.

use std::fs;

use serde::Deserialize;

use super::Fixture;
use crate::write::{WriteError, WriteErrorKind, WriteReport};
use crate::{Config, Secret};

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Appearance {
    mode: String,
    theme: String,
}

#[derive(Debug, Deserialize, Config)]
struct Server {
    port: u16,
}

#[derive(Debug, Deserialize, Config)]
#[expect(dead_code, reason = "only its declared secret matters")]
struct Database {
    user: String,
    password: Secret<String>,
}

const APPEARANCE: &str = "[appearance]\nmode = \"light\"\ntheme = \"latte\"\n";

fn set_mode(mode: &str) -> impl FnOnce(&mut crate::FileEdit<'_>) -> Result<(), WriteError> {
    move |file| file.set("appearance.mode", mode)
}

fn kind<T: std::fmt::Debug>(result: Result<T, WriteError>) -> WriteErrorKind {
    result.expect_err("the edit fails").into_kind()
}

#[test]
fn an_edit_writes_the_file_and_updates_a_live_value_before_it_returns() {
    let fixture = Fixture::new(Some(APPEARANCE));
    let appearance = fixture
        .reloader
        .bind::<Appearance>("appearance")
        .expect("bind appearance");

    let report = fixture
        .reloader
        .edit_file(set_mode("dark"))
        .expect("the edit commits");

    assert_eq!(appearance.get().mode, "dark");
    assert_eq!(appearance.get().theme, "latte");
    assert!(report.written);
    assert!(!report.created);
    assert_eq!(report.reload.generation, 1);
    assert_eq!(report.reload.changed, 1);
    assert!(report.shadowed.is_empty());
    assert_eq!(report.target.path, fixture.path());
    assert_eq!(
        fixture.text().as_deref(),
        Some("[appearance]\nmode = \"dark\"\ntheme = \"latte\"\n")
    );
}

#[test]
fn an_edit_keeps_the_crlf_line_endings_of_the_file() {
    let document = "# Settings\r\n[server]\r\nport = 8080\r\n";
    let replaced = "# Settings\r\n[server]\r\nport = 9090\r\n";
    let fixture = Fixture::new(Some(document));

    fixture
        .reloader
        .edit_file(|file| file.set("server.port", &9090))
        .expect("the value is replaced");
    let after_replacing = fixture.text();
    // upwell-format 0.2.0 ends an added line in `\n`, so only the lines already there are compared.
    fixture
        .reloader
        .edit_file(|file| file.set("server.host", "localhost"))
        .expect("the key is added");
    let after_adding = fixture.text().expect("the file exists");

    assert_eq!(after_replacing.as_deref(), Some(replaced));
    assert!(after_adding.starts_with(replaced), "{after_adding:?}");
    assert_eq!(
        fixture
            .reloader
            .get::<String>("server.host")
            .expect("the added key reads back"),
        "localhost"
    );
}

#[test]
fn an_edit_creates_an_absent_target_with_only_the_keys_it_sets() {
    let fixture = Fixture::with_env(None, &[("APP_APPEARANCE__THEME", "frappe")]);

    let report: WriteReport = fixture
        .reloader
        .edit_file(set_mode("dark"))
        .expect("the edit commits");

    assert!(report.created);
    assert!(report.written);
    assert_eq!(
        fixture.text().as_deref(),
        Some("[appearance]\nmode = \"dark\"\n"),
        "nothing from the environment is copied into the file"
    );
    assert_eq!(
        fixture
            .reloader
            .get::<String>("appearance.mode")
            .expect("the edit is committed"),
        "dark"
    );
    assert_eq!(fixture.reloader.write_target(), Some(report.target));
}

#[test]
fn an_edit_a_bound_type_rejects_is_not_written() {
    let text = "[server]\nport = 8080\n";
    let fixture = Fixture::new(Some(text));
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    let rejected = fixture
        .reloader
        .edit_file(|file| file.set("server.port", "not a port"));

    assert!(
        matches!(kind(rejected), WriteErrorKind::Rejected(_)),
        "the binding fails to deserialize"
    );
    assert_eq!(
        fixture.text().as_deref(),
        Some(text),
        "byte for byte unchanged"
    );
    assert_eq!(server.get().port, 8080);
    assert_eq!(fixture.reloader.generation(), 0);
}

#[test]
fn a_file_changed_between_staging_and_commit_is_a_conflict() {
    let hand_edit = "[appearance]\nmode = \"auto\"\ntheme = \"latte\"\n";
    let fixture = Fixture::new(Some(APPEARANCE));
    let staged = fixture
        .reloader
        .stage_edit(None, set_mode("dark"))
        .expect("the edit stages");

    fs::write(fixture.path(), hand_edit).expect("edit the file by hand");
    let conflict = staged.commit();

    assert!(
        matches!(kind(conflict), WriteErrorKind::Conflict { target } if target.path == fixture.path())
    );
    assert_eq!(fixture.text().as_deref(), Some(hand_edit));
    assert_eq!(fixture.reloader.generation(), 0, "nothing was published");
}

#[test]
fn a_reload_committed_between_staging_and_commit_still_publishes_the_edit() {
    let fixture = Fixture::new(Some(APPEARANCE));
    let appearance = fixture
        .reloader
        .bind::<Appearance>("appearance")
        .expect("bind appearance");
    let staged = fixture
        .reloader
        .stage_edit(None, set_mode("dark"))
        .expect("the edit stages");

    let other = fixture
        .reloader
        .bind::<Appearance>("appearance")
        .expect("a new binding makes the staged reload stale");
    let report = staged.commit().expect("the edit commits through a reload");

    assert!(report.written);
    assert_eq!(appearance.get().mode, "dark");
    assert_eq!(other.get().mode, "dark");
}

#[test]
fn an_edit_that_changes_nothing_writes_nothing() {
    let fixture = Fixture::new(Some(APPEARANCE));
    let modified = fs::metadata(fixture.path())
        .and_then(|metadata| metadata.modified())
        .expect("read the modification time");

    let report = fixture
        .reloader
        .edit_file(set_mode("light"))
        .expect("the edit succeeds");
    let absent = Fixture::new(None)
        .reloader
        .edit_file(|_| Ok::<_, WriteError>(()))
        .expect("an empty edit succeeds");

    assert!(!report.written);
    assert_eq!(report.reload.generation, 0);
    assert_eq!(
        fs::metadata(fixture.path())
            .and_then(|metadata| metadata.modified())
            .expect("read the modification time"),
        modified
    );
    assert!(
        !absent.written && !absent.created,
        "an absent file stays absent"
    );
}

#[test]
fn a_leaf_the_environment_overrides_is_reported_shadowed() {
    let fixture = Fixture::with_env(Some(APPEARANCE), &[("APP_APPEARANCE__MODE", "light")]);
    let appearance = fixture
        .reloader
        .bind::<Appearance>("appearance")
        .expect("bind appearance");

    let report = fixture
        .reloader
        .edit_file(|file| {
            file.set("appearance.mode", "dark")?;
            file.set("appearance.theme", "mocha")
        })
        .expect("the edit commits");

    assert_eq!(report.shadowed, ["appearance.mode"]);
    assert_eq!(appearance.get().mode, "light", "the environment still wins");
    assert_eq!(appearance.get().theme, "mocha");
}

#[test]
fn a_secret_of_a_bound_or_registered_type_is_refused() {
    let text = "[db]\npassword = \"${DB_PASSWORD:none}\"\nuser = \"app\"\n";
    let bound = Fixture::new(Some(text));
    let _database = bound.reloader.bind::<Database>("db").expect("bind db");
    let registered = Fixture::with_manager(Some(text), &[], |manager| {
        manager.with_config::<Database>("store")
    });

    for (fixture, path) in [(&bound, "db.password"), (&registered, "store.password")] {
        let refused = fixture.reloader.edit_file(|file| file.set(path, "hunter2"));

        assert!(
            matches!(kind(refused), WriteErrorKind::Secret { path: refused } if refused == path)
        );
        assert_eq!(fixture.text().as_deref(), Some(text));
    }
}

#[test]
fn a_template_in_the_file_is_refused_unless_the_edit_replaces_templates() {
    let text = "[appearance]\nmode = \"light\"\ntheme = \"${THEME:latte}\"\n";
    let fixture = Fixture::new(Some(text));

    let refused = fixture
        .reloader
        .edit_file(|file| file.set("appearance.theme", "mocha"));
    let unchanged = fixture.text();
    fixture
        .reloader
        .edit_file(|file| file.replace_templates().set("appearance.theme", "mocha"))
        .expect("the edit replaces the template");

    assert!(
        matches!(kind(refused), WriteErrorKind::Templated { path } if path == "appearance.theme")
    );
    assert_eq!(unchanged.as_deref(), Some(text));
    assert_eq!(
        fixture.text().as_deref(),
        Some("[appearance]\nmode = \"light\"\ntheme = \"mocha\"\n")
    );
}

#[test]
fn an_edit_names_a_write_target_or_fails() {
    let fixture = Fixture::new(Some(APPEARANCE));
    let elsewhere = fixture.dir.path().join("other.toml");

    let at_target = fixture
        .reloader
        .edit_file_at(&fixture.path(), set_mode("dark"));
    let not_writable = fixture.reloader.edit_file_at(&elsewhere, set_mode("dark"));

    assert!(at_target.expect("the target is writable").written);
    assert!(
        matches!(kind(not_writable), WriteErrorKind::NotWritable { path } if path == elsewhere)
    );
    assert!(!elsewhere.exists());
}

#[test]
fn a_configuration_without_a_writable_file_cannot_be_edited() {
    let reloader = crate::Reloader::new(
        crate::ConfigManager::<crate::Toml>::from_str(APPEARANCE).expect("load the document"),
    );

    let refused = reloader.edit_file(set_mode("dark"));

    assert!(matches!(kind(refused), WriteErrorKind::NoWritableSource));
}

#[test]
fn a_file_that_no_longer_parses_cannot_be_edited() {
    let fixture = Fixture::new(Some(APPEARANCE));
    fs::write(fixture.path(), "[appearance\n").expect("break the file");

    let refused = fixture.reloader.edit_file(set_mode("dark"));

    assert!(matches!(kind(refused), WriteErrorKind::Parse { path, .. } if path == fixture.path()));
    assert_eq!(fixture.text().as_deref(), Some("[appearance\n"));
}

#[test]
fn an_edit_sees_only_the_file_and_may_fail_with_its_own_error() {
    #[derive(Debug)]
    #[expect(dead_code, reason = "the write error is only matched")]
    enum AppError {
        Write(WriteError),
        Declined { saw_environment: bool },
    }

    impl From<WriteError> for AppError {
        fn from(error: WriteError) -> Self {
            Self::Write(error)
        }
    }

    let fixture = Fixture::with_env(Some(APPEARANCE), &[("APP_EXTRA__KEY", "x")]);

    let outcome = fixture.reloader.edit_file(|file| {
        file.set("appearance.theme", "mocha")?;

        Err(AppError::Declined {
            saw_environment: file.get("extra.key").is_some(),
        })
    });

    assert!(
        matches!(
            outcome,
            Err(AppError::Declined {
                saw_environment: false
            })
        ),
        "{outcome:?}"
    );
    assert_eq!(
        fixture.text().as_deref(),
        Some(APPEARANCE),
        "nothing was written"
    );
}
