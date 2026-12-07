//! The check of the base defaults against bound types: the keys each binding accepts, and the
//! typed reads that report a key it does not.

#![allow(dead_code)]

use std::collections::HashMap;

use serde::Deserialize;

use super::*;
use crate::managed::{ConfigManager, Defaults};
use crate::sources::Memory;
use crate::sources::tests::Lines;
use crate::{Config, Reloader, StaticValue};

#[derive(Deserialize, Config)]
#[serde(rename_all = "kebab-case")]
struct Server {
    listen_port: Option<u16>,
    #[serde(rename = "host")]
    bind_host: Option<String>,
}

#[derive(Deserialize, Config)]
struct Aliased {
    #[serde(alias = "addr", alias = "address")]
    host: Option<String>,
}

#[derive(Deserialize, Config)]
struct Tls {
    cert_file: Option<String>,
}

#[derive(Deserialize, Config)]
struct Listener {
    tls: Option<Tls>,
    backup: Option<Tls>,
    port: Option<u16>,
}

#[derive(Deserialize, Config)]
struct Common {
    region: Option<String>,
}

#[derive(Deserialize, Config)]
struct Flattened {
    name: Option<String>,
    #[serde(flatten)]
    common: Common,
}

#[derive(Deserialize, Config)]
struct Open {
    name: Option<String>,
    #[serde(flatten)]
    rest: HashMap<String, String>,
}

#[derive(Deserialize, Config)]
#[config(path = "db.primary")]
struct Db {
    port: Option<String>,
}

/// A table of `entries`.
fn table_of(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// A table of `entries` under the dotted `path`.
fn at(path: &str, entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    path.rsplit('.').fold(table_of(entries), |inner, segment| {
        ConfigValue::Table(vec![(segment.to_string(), inner)])
    })
}

fn leaf(text: &str) -> ConfigValue {
    ConfigValue::parsed_str(text).expect("a plain string")
}

/// The key and type name of an [`UnknownDefault`](ConfigErrorKind::UnknownDefault) at `path`.
fn rejected(result: Result<(), ConfigError>, path: &str) -> (String, &'static str) {
    let error = result.expect_err("the base sets a key the type does not read");

    match error.into_kind() {
        ConfigErrorKind::UnknownDefault {
            path: reported,
            key,
            type_name,
        } if reported == path => (key, type_name),
        other => panic!("expected UnknownDefault at {path}, got {other:?}"),
    }
}

#[test]
fn check_accepts_renamed_fields() {
    let base = at(
        "server",
        vec![("listen-port", ConfigValue::Int(80)), ("host", leaf("a"))],
    );
    let by_ident = at("server", vec![("listen_port", ConfigValue::Int(80))]);

    let (key, type_name) = rejected(check_base::<Server>(&by_ident, "server"), "server");

    assert!(check_base::<Server>(&base, "server").is_ok());
    assert_eq!(key, "listen_port", "serde reads the renamed key only");
    assert!(type_name.ends_with("Server"), "{type_name}");
}

#[test]
fn check_accepts_aliases() {
    for key in ["host", "addr", "address"] {
        let base = at("peer", vec![(key, leaf("a"))]);

        assert!(check_base::<Aliased>(&base, "peer").is_ok(), "{key}");
    }
}

#[test]
fn check_recurses_into_nested() {
    let valid = at(
        "listener",
        vec![
            ("port", ConfigValue::Int(1)),
            ("tls", table_of(vec![("cert_file", leaf("a"))])),
            ("backup", table_of(vec![("cert_file", leaf("b"))])),
        ],
    );

    assert!(check_base::<Listener>(&valid, "listener").is_ok());

    for field in ["tls", "backup"] {
        let base = at(
            "listener",
            vec![(field, table_of(vec![("cert_fil", leaf("a"))]))],
        );

        let (key, type_name) = rejected(check_base::<Listener>(&base, "listener"), "listener");

        assert_eq!(key, format!("{field}.cert_fil"));
        assert!(type_name.ends_with("Tls"), "{type_name}");
    }
}

#[test]
fn check_flattened_struct_and_map() {
    let flattened = at("service", vec![("name", leaf("a")), ("region", leaf("eu"))]);
    let typo = at("service", vec![("regoin", leaf("eu"))]);
    let open = at(
        "service",
        vec![("name", leaf("a")), ("anything", leaf("b"))],
    );

    let (key, type_name) = rejected(check_base::<Flattened>(&typo, "service"), "service");

    assert!(check_base::<Flattened>(&flattened, "service").is_ok());
    assert_eq!(key, "regoin");
    assert!(type_name.ends_with("Flattened"), "{type_name}");
    assert!(
        check_base::<Open>(&open, "service").is_ok(),
        "a flattened map takes any key"
    );
}

#[test]
fn check_rejects_typo() {
    let base = at("db.primary", vec![("prot", leaf("5432"))]);

    let (key, type_name) = rejected(check_base::<Db>(&base, "db.primary"), "db.primary");

    assert_eq!(key, "prot");
    assert!(type_name.ends_with("Db"), "{type_name}");
}

#[test]
fn check_allows_unbound_paths() {
    let base = at("db.primary", vec![("port", leaf("5432"))]);
    let scalar = at("db", vec![("primary", leaf("not a table"))]);

    assert!(
        check_base::<Db>(&base, "db.replica").is_ok(),
        "nothing there"
    );
    assert!(
        check_base::<Db>(&scalar, "db.primary").is_ok(),
        "not a table"
    );
}

static TYPO_TREE: StaticValue = StaticValue::Table(&[(
    "db",
    StaticValue::Table(&[
        (
            "primary",
            StaticValue::Table(&[("prot", StaticValue::Str("5432"))]),
        ),
        (
            "cache",
            StaticValue::Table(&[("ttl", StaticValue::Str("1"))]),
        ),
    ]),
)]);

static TYPO: Defaults = Defaults::from_static("defaults.toml", &TYPO_TREE);

static CLEAN_TREE: StaticValue = StaticValue::Table(&[(
    "db",
    StaticValue::Table(&[(
        "primary",
        StaticValue::Table(&[("port", StaticValue::Str("5432"))]),
    )]),
)]);

static CLEAN: Defaults = Defaults::from_static("defaults.toml", &CLEAN_TREE);

#[test]
fn check_ignores_user_sources() {
    let manager = ConfigManager::builder()
        .defaults(&CLEAN)
        .source(Memory::new(Lines, "db.primary.prot = 1\n"))
        .load()
        .expect("the load succeeds");

    let db = manager
        .get_config::<Db>("db.primary")
        .expect("a stray key in a user source is accepted");

    assert_eq!(db.port.as_deref(), Some("5432"));
}

#[test]
fn typo_fails_first_typed_read() {
    let manager = ConfigManager::builder()
        .defaults(&TYPO)
        .load()
        .expect("the load does not check");

    let read = manager.get_config::<Db>("db.primary").map(drop);
    let declared = manager.get_declared::<Db>().map(drop);
    let unbound = manager.get::<String>("db.cache.ttl");
    let reloader = Reloader::new(manager);
    let bound = reloader.bind::<Db>("db.primary").map(drop);
    let bound_declared = reloader.bind_declared::<Db>().map(drop);

    for result in [read, declared, bound, bound_declared] {
        let (key, _) = rejected(result, "db.primary");

        assert_eq!(key, "prot");
    }

    assert_eq!(
        unbound.expect("a plain read is not checked"),
        "1",
        "a key under a path no binding covers is allowed"
    );
}

#[test]
fn unknown_default_names_no_value() {
    let manager = ConfigManager::builder()
        .defaults(&TYPO)
        .load()
        .expect("the load succeeds");

    let error = manager
        .get_config::<Db>("db.primary")
        .err()
        .expect("the typo is rejected");
    let message = error.to_string();

    assert!(message.contains("'prot'"), "{message}");
    assert!(message.contains("'db.primary'"), "{message}");
    assert!(message.contains("Db"), "{message}");
    assert!(!message.contains("5432"), "{message}");
}
