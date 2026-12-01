// The bound value is never read: these tests inspect the snapshot beside it.
#![allow(dead_code)]

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use super::*;
use crate::{Config, ProviderError, Resolver, Secret};

#[derive(Debug, Deserialize, Config)]
struct Database {
    password: Secret<String>,
}

/// A resolver whose `DB_PASSWORD` a test can change between passes.
struct PasswordResolver(Arc<Mutex<String>>);

impl Resolver for PasswordResolver {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        let value = self.0.lock().expect("password lock").clone();

        Ok((key == "DB_PASSWORD").then_some(Cow::Owned(value)))
    }
}

fn base() -> ConfigValue {
    let password = ConfigValue::parsed_str("${DB_PASSWORD}").expect("valid template");

    ConfigValue::Table(vec![(
        "db".to_string(),
        ConfigValue::Table(vec![("password".to_string(), password)]),
    )])
}

fn committed(password: &Arc<Mutex<String>>) -> (ResolverChain, ConfigSnapshot) {
    let resolvers = ResolverChain(vec![Box::new(PasswordResolver(Arc::clone(password)))]);

    let (_, snapshot) =
        config_with_snapshot::<Database>(&resolvers, &base(), "db").expect("db binds");

    (resolvers, snapshot)
}

#[test]
fn a_snapshot_records_its_placeholders_without_their_values() {
    let password = Arc::new(Mutex::new("hunter2".to_string()));

    let (_, snapshot) = committed(&password);

    let printed = format!("{:?}", snapshot.resolved);

    assert_eq!(snapshot.resolved.len(), 1);
    assert!(printed.contains("DB_PASSWORD"), "{printed}");
    assert!(!printed.contains("hunter2"), "{printed}");
}

#[test]
fn an_unchanged_resolver_value_matches_the_snapshot() {
    let password = Arc::new(Mutex::new("hunter2".to_string()));

    let (resolvers, snapshot) = committed(&password);

    assert!(snapshot_matches::<Database>(
        &resolvers,
        &base(),
        "db",
        &snapshot
    ));
}

#[test]
fn a_changed_resolver_value_no_longer_matches_the_snapshot() {
    let password = Arc::new(Mutex::new("hunter2".to_string()));

    let (resolvers, snapshot) = committed(&password);
    *password.lock().expect("password lock") = "hunter3".to_string();

    assert!(!snapshot_matches::<Database>(
        &resolvers,
        &base(),
        "db",
        &snapshot
    ));
}
