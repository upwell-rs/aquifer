use std::collections::HashMap;

use serde::Deserialize;

use super::*;
use crate::{ConfigValue, MapResolver, ResolverChain, from_value};

#[derive(Debug, Deserialize)]
struct Database {
    password: Secret<String>,
    port: Secret<u16>,
}

fn leaf(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("valid template")
}

fn database_tree(password: ConfigValue, port: ConfigValue) -> ConfigValue {
    ConfigValue::Table(vec![
        ("password".to_string(), password),
        ("port".to_string(), port),
    ])
}

fn resolvers(pairs: &[(&str, &str)]) -> ResolverChain {
    let values: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    ResolverChain(vec![Box::new(MapResolver(values))])
}

#[test]
fn a_secret_binds_from_a_file_value() {
    let tree = database_tree(leaf("hunter2"), ConfigValue::Int(5432));

    let database: Database = from_value(&tree, &ResolverChain::empty()).expect("binds");

    assert_eq!(database.password.expose(), "hunter2");
    assert_eq!(*database.port.expose(), 5432);
}

#[test]
fn a_secret_binds_from_a_placeholder_with_the_inner_types_coercion() {
    let tree = database_tree(leaf("${DB_PASSWORD}"), leaf("${DB_PORT}"));
    let resolvers = resolvers(&[("DB_PASSWORD", "hunter2"), ("DB_PORT", "5432")]);

    let database: Database = from_value(&tree, &resolvers).expect("binds");

    assert_eq!(database.password.expose(), "hunter2");
    assert_eq!(*database.port.expose(), 5432);
}

#[test]
fn a_secret_that_fails_to_coerce_names_neither_its_value_nor_its_text() {
    let tree = database_tree(leaf("${DB_PASSWORD}"), leaf("${DB_PORT}"));
    let resolvers = resolvers(&[("DB_PASSWORD", "hunter2"), ("DB_PORT", "not-a-port")]);

    let error = from_value::<Database>(&tree, &resolvers).expect_err("the port is not a number");

    assert_eq!(
        error.to_string(),
        "at 'port': cannot parse resolved value as u16"
    );
}

#[test]
fn debug_is_redacted_wherever_the_secret_is_formatted() {
    let tree = database_tree(leaf("hunter2"), ConfigValue::Int(5432));

    let database: Database = from_value(&tree, &ResolverChain::empty()).expect("binds");

    assert_eq!(format!("{:?}", database.password), "Secret(..)");
    assert_eq!(format!("{:#?}", database.port), "Secret(..)");

    let printed = format!("{database:?}");

    assert!(!printed.contains("hunter2"), "{printed}");
    assert!(!printed.contains("5432"), "{printed}");
}

#[test]
fn into_exposed_returns_the_value_and_clone_copies_it() {
    let secret = Secret::new("hunter2".to_string());

    let copy = secret.clone();

    assert_eq!(secret.into_exposed(), "hunter2");
    assert_eq!(copy.expose(), "hunter2");
    assert_eq!(Secret::from(7_u16).into_exposed(), 7);
    assert_eq!(Secret::<String>::default().expose(), "");
}

#[test]
fn a_secret_describes_its_inner_value() {
    let schema = <Secret<u16> as DescribedValue>::describe();

    assert!(matches!(schema, ValueSchema::Integer { signed: false }));
}

#[cfg(feature = "zeroize")]
mod zeroize {
    use ::zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

    use super::*;

    #[derive(Debug, Deserialize)]
    struct Wiped {
        password: Secret<Zeroizing<String>>,
    }

    fn assert_zeroize_on_drop<T: ZeroizeOnDrop>() {}

    #[test]
    fn zeroize_wipes_the_value_in_place() {
        let mut secret = Secret::new("hunter2".to_string());

        secret.zeroize();

        assert_eq!(secret.expose(), "");
    }

    #[test]
    fn a_zeroizing_secret_binds_from_a_placeholder_and_wipes_on_drop() {
        let tree = ConfigValue::Table(vec![("password".to_string(), leaf("${DB_PASSWORD}"))]);
        let resolvers = resolvers(&[("DB_PASSWORD", "hunter2")]);

        let wiped: Wiped = from_value(&tree, &resolvers).expect("binds");

        assert_eq!(wiped.password.expose().as_str(), "hunter2");
        assert_eq!(format!("{wiped:?}"), "Wiped { password: Secret(..) }");
        assert_zeroize_on_drop::<Secret<Zeroizing<String>>>();
    }
}
