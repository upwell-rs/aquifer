//! `Secret<T>` through the derive and the manager: binding, schema marking and redaction.

#![cfg(all(feature = "derive", feature = "toml"))]

use std::collections::HashMap;

use aquifer::schema::{ConfigShape, FieldSchema};
use aquifer::{Config, ConfigManager, ConfigProperties, MapResolver, ResolverChain, Secret, Toml};
use serde::Deserialize;

/// The database connection.
#[derive(Debug, Deserialize, Config)]
#[config(path = "db")]
struct Database {
    user: String,
    #[config(default = "${DB_PASSWORD:fallback-password}")]
    password: Secret<String>,
    token: Option<Secret<String>>,
}

fn fields() -> &'static [FieldSchema] {
    match Database::SCHEMA.shape {
        ConfigShape::Struct(fields) => fields,
        other => panic!("expected a struct shape, got {other:?}"),
    }
}

fn manager(text: &str, pairs: &[(&str, &str)]) -> ConfigManager<Toml> {
    let values: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    ConfigManager::<Toml>::from_str(text)
        .expect("parse config")
        .with_resolvers(ResolverChain(vec![Box::new(MapResolver(values))]))
}

#[test]
fn a_derived_secret_binds_from_its_default_and_from_the_file() {
    let manager = manager(
        "[db]\nuser = \"app\"\ntoken = \"t0ken\"\n",
        &[("DB_PASSWORD", "hunter2")],
    );

    let database = manager.get_declared::<Database>().expect("db binds");

    assert_eq!(database.user, "app");
    assert_eq!(database.password.expose(), "hunter2");
    assert_eq!(
        database.token.as_ref().map(|token| token.expose().as_str()),
        Some("t0ken")
    );

    let printed = format!("{database:?}");

    assert!(printed.contains("app"), "{printed}");
    assert!(!printed.contains("hunter2"), "{printed}");
    assert!(!printed.contains("t0ken"), "{printed}");
}

#[test]
fn the_schema_marks_fields_whose_type_names_secret() {
    let fields = fields();

    let secret: Vec<(&str, bool)> = fields
        .iter()
        .map(|field| (field.name, field.secret))
        .collect();

    assert_eq!(
        secret,
        [("user", false), ("password", true), ("token", true)]
    );
}

#[test]
fn a_secret_fields_schema_debug_hides_its_default() {
    let fields = fields();

    let printed = format!("{:?}", fields[1]);

    assert_eq!(fields[1].default, Some("${DB_PASSWORD:fallback-password}"));
    assert!(printed.contains("secret: true"), "{printed}");
    assert!(!printed.contains("fallback-password"), "{printed}");
}
