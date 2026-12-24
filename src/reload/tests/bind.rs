//! Binding a path, and the defaults that fill it.

use super::*;
use crate::ConfigErrorKind;

#[test]
fn bind_reads_the_committed_value_at_generation_zero() {
    let fixture = Fixture::new("[server]\nport = 1\n");

    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    assert_eq!(*server.get(), Server { port: 1 });
    assert_eq!(server.generation(), 0);
    assert_eq!(fixture.reloader.generation(), 0);
}

#[test]
fn bind_fails_for_a_missing_path_without_defaults() {
    let fixture = Fixture::new("[server]\nport = 1\n");

    let bound = fixture.reloader.bind::<Server>("missing");

    assert!(
        matches!(bound, Err(ref error) if matches!(error.kind(), ConfigErrorKind::MissingPath { path } if path == "missing"))
    );
}

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Tuning {
    level: Option<u8>,
}

#[test]
fn an_all_option_binding_follows_its_table_appearing_and_disappearing() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let tuning = fixture
        .reloader
        .bind::<Tuning>("tuning")
        .expect("bind from an empty table");

    assert_eq!(*tuning.get(), Tuning { level: None });

    fixture.write("[tuning]\nlevel = 3\n");
    fixture.reloader.reload().expect("reload with the table");

    assert_eq!(*tuning.get(), Tuning { level: Some(3) });

    fixture.write("[server]\nport = 1\n");
    fixture.reloader.reload().expect("reload without the table");

    assert_eq!(*tuning.get(), Tuning { level: None });
}

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Listener {
    #[config(default = "80")]
    port: u16,
    #[config(default = "host:${listener.port}")]
    addr: String,
}

#[test]
fn a_binding_that_only_has_defaults_binds_and_stays_unchanged() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let listener = fixture
        .reloader
        .bind::<Listener>("listener")
        .expect("bind from defaults");

    let staged = fixture.reloader.stage().expect("stage");

    assert_eq!(
        *listener.get(),
        Listener {
            port: 80,
            addr: "host:80".into()
        }
    );
    assert!(
        staged.changed().is_empty(),
        "a default referencing a sibling default is stable"
    );
    assert!(staged.is_empty());
}
