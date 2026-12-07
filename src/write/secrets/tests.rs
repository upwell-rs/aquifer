#![allow(dead_code)]

use std::collections::HashMap;

use serde::Deserialize;

use super::*;
use crate::schema::config_value_schema;
use crate::{Config, ConfigProperties, Secret};

#[derive(Deserialize, Config)]
struct Credentials {
    user: String,
    password: Secret<String>,
}

#[derive(Deserialize, Config)]
struct Extra {
    api_key: Secret<String>,
}

/// Internally tagged: a variant's fields sit beside the tag.
#[derive(Deserialize, Config)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Auth {
    Token { token: Secret<String> },
    Anonymous,
}

/// Externally tagged: a variant's fields sit under its name.
#[derive(Deserialize, Config)]
#[serde(rename_all = "snake_case")]
enum Backend {
    Remote { key: Secret<String> },
    Local,
}

#[derive(Deserialize, Config)]
struct App {
    name: String,
    db: Credentials,
    replica: Option<Credentials>,
    servers: HashMap<String, Credentials>,
    tokens: HashMap<String, Secret<String>>,
    #[serde(flatten)]
    extra: Extra,
    auth: Auth,
    backend: Backend,
    pool: Vec<Credentials>,
}

/// A type that holds itself.
#[derive(Deserialize, Config)]
struct Tree {
    secret: Secret<String>,
    child: Option<Box<Tree>>,
}

fn secrets_of<T: ConfigProperties>(path: &str) -> SecretPaths {
    let schema = config_value_schema::<T>();

    SecretPaths::of([(path, &schema)])
}

/// Each secret path as dotted text, `*` for a segment matching any key.
fn dotted(secrets: &SecretPaths) -> Vec<String> {
    secrets
        .paths
        .iter()
        .map(|path| {
            path.iter()
                .map(|key| match key {
                    Key::Name(name) => name.as_str(),
                    Key::Any => "*",
                })
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect()
}

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn text(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

#[test]
fn the_walk_finds_every_declared_secret_below_the_binding_path() {
    let secrets = secrets_of::<App>("app");

    assert_eq!(
        dotted(&secrets),
        [
            "app.db.password",
            "app.replica.password",
            "app.servers.*.password",
            "app.tokens",
            "app.api_key",
            "app.auth.token",
            "app.backend.remote.key",
            "app.pool.*.password",
        ]
    );
}

#[test]
fn a_root_binding_adds_no_prefix() {
    assert_eq!(dotted(&secrets_of::<Credentials>("")), ["password"]);
}

#[test]
fn a_recursive_type_ends_at_its_first_repetition() {
    assert_eq!(dotted(&secrets_of::<Tree>("tree")), ["tree.secret"]);
}

#[test]
fn a_secret_path_and_any_path_below_it_are_guarded() {
    let secrets = secrets_of::<App>("app");
    let guarded = [
        "app.db.password",
        "app.db.password.inner",
        "app.servers.eu.password",
        "app.tokens.github",
        "app.api_key",
        "app.auth.token",
        "app.backend.remote.key",
    ];
    let free = [
        "app.name",
        "app.db.user",
        "app.servers.eu.user",
        "app.backend.local",
        "other.db.password",
    ];

    for path in guarded {
        let segments: Vec<&str> = path.split('.').collect();

        assert!(secrets.guards(&segments, &text("x")), "{path}");
    }

    for path in free {
        let segments: Vec<&str> = path.split('.').collect();

        assert!(!secrets.guards(&segments, &text("x")), "{path}");
    }
}

#[test]
fn a_table_is_guarded_only_when_it_holds_a_secret() {
    let secrets = secrets_of::<App>("app");
    let cases = [
        ("app.db", table(vec![("password", text("x"))]), true),
        ("app.db", table(vec![("user", text("u"))]), false),
        (
            "app",
            table(vec![("db", table(vec![("password", text("x"))]))]),
            true,
        ),
        (
            "app.servers",
            table(vec![("eu", table(vec![("password", text("x"))]))]),
            true,
        ),
        (
            "app.servers",
            table(vec![("eu", table(vec![("user", text("u"))]))]),
            false,
        ),
        (
            "app.pool",
            ConfigValue::Array(vec![
                table(vec![("user", text("u"))]),
                table(vec![("password", text("x"))]),
            ]),
            true,
        ),
        (
            "app.pool",
            ConfigValue::Array(vec![table(vec![("user", text("u"))])]),
            false,
        ),
        ("app.db", text("not a table"), false),
    ];

    for (path, value, expected) in cases {
        let segments: Vec<&str> = path.split('.').collect();

        assert_eq!(secrets.guards(&segments, &value), expected, "{path}");
    }
}

#[test]
fn no_bindings_guard_nothing() {
    let secrets = SecretPaths::default();

    assert!(!secrets.guards(&["db", "password"], &text("x")));
}
