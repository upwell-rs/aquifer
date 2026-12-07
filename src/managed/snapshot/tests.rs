// The bound value is never read: these tests inspect the snapshot beside it.
#![allow(dead_code)]

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use super::*;
use crate::{Config, ProviderError, Resolver, Secret};

/// Reads every listed field of a struct with [`ConfigReader::get`], so the types here bind
/// without serde. Under `serde-blanket`, where they cannot keep `codec = manual`, they derive
/// `Deserialize` and read through the blanket impl instead.
macro_rules! fields_codec {
    ($ty:ident { $($field:ident),+ }) => {
        #[cfg(not(feature = "serde-blanket"))]
        impl crate::Codec for $ty {
            fn decode<R: crate::Resolve>(
                mut reader: crate::ConfigReader<'_, '_, R>,
            ) -> Result<Self, crate::TemplateError> {
                Ok(Self {
                    $($field: reader.get(stringify!($field))?,)+
                })
            }
        }
    };
}

#[derive(Debug, Config)]
#[cfg_attr(not(feature = "serde-blanket"), config(codec = manual))]
#[cfg_attr(feature = "serde-blanket", derive(serde::Deserialize))]
struct Database {
    password: Secret<String>,
}

fields_codec!(Database { password });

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
        config_with_snapshot::<Database>(&resolvers, None, &base(), "db").expect("db binds");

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

#[derive(Debug, Config)]
#[cfg_attr(not(feature = "serde-blanket"), config(codec = manual))]
#[cfg_attr(feature = "serde-blanket", derive(serde::Deserialize))]
struct Tuning {
    level: Option<u8>,
}

fields_codec!(Tuning { level });

#[test]
fn an_absent_table_binds_a_type_built_from_nothing() {
    let (value, snapshot) =
        config_with_snapshot::<Tuning>(&ResolverChain::empty(), None, &base(), "tuning")
            .expect("all-Option type binds");

    assert_eq!(value.level, None);
    assert_eq!(snapshot.raw, None);
    assert!(snapshot_matches::<Tuning>(
        &ResolverChain::empty(),
        &base(),
        "tuning",
        &snapshot
    ));
}

#[test]
fn an_absent_table_of_a_type_with_a_required_field_is_missing_path() {
    let password = Arc::new(Mutex::new("hunter2".to_string()));
    let (resolvers, _) = committed(&password);

    let bound = config_with_snapshot::<Database>(&resolvers, None, &base(), "absent");

    assert!(
        matches!(bound.err().map(ConfigError::into_kind), Some(ConfigErrorKind::MissingPath { path }) if path == "absent")
    );
}

#[test]
fn a_present_table_failing_to_deserialize_is_a_substitution_error() {
    let tree = ConfigValue::Table(vec![(
        "tuning".to_string(),
        ConfigValue::Table(vec![(
            "level".to_string(),
            ConfigValue::parsed_str("${NOPE}").expect("valid template"),
        )]),
    )]);

    let bound = config_with_snapshot::<Tuning>(&ResolverChain::empty(), None, &tree, "tuning");

    assert!(matches!(
        bound.err().map(ConfigError::into_kind),
        Some(ConfigErrorKind::Substitution { .. })
    ));
}

#[derive(Debug, Config)]
#[cfg_attr(not(feature = "serde-blanket"), config(codec = manual))]
#[cfg_attr(feature = "serde-blanket", derive(serde::Deserialize))]
struct BrokenDefault {
    #[config(default = "${NOPE}")]
    #[allow(dead_code)]
    name: String,
}

fields_codec!(BrokenDefault { name });

#[test]
fn an_absent_table_keeps_the_error_of_a_default_that_fails_to_resolve() {
    let bound =
        config_with_snapshot::<BrokenDefault>(&ResolverChain::empty(), None, &base(), "absent");

    assert!(
        matches!(bound.err().map(ConfigError::into_kind), Some(ConfigErrorKind::Substitution { path, .. }) if path == "absent")
    );
}
