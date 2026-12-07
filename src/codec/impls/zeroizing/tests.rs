//! `Zeroizing<T>` reads like `T`, at the top level of a manager read and as an absent field.

use std::collections::HashMap;

use zeroize::Zeroizing;

use crate::sources::Memory;
use crate::{
    Codec, ConfigManager, ConfigReader, ConfigValue, MapResolver, Resolve, ResolverChain, Secret,
    TemplateError, decode,
};

/// A manager over one in-memory tree whose `db.password` is `${DB_PASSWORD}`, resolved to
/// `hunter2`.
fn manager() -> ConfigManager<crate::format::Nil> {
    let password = ConfigValue::parsed_str("${DB_PASSWORD}").expect("valid template");
    let tree = ConfigValue::Table(vec![(
        "db".to_string(),
        ConfigValue::Table(vec![("password".to_string(), password)]),
    )]);
    let values = HashMap::from([("DB_PASSWORD".to_string(), "hunter2".to_string())]);

    ConfigManager::builder()
        .formats::<crate::format::Nil>()
        .resolvers(ResolverChain(vec![Box::new(MapResolver(values))]))
        .source(Memory::tree(tree))
        .load()
        .expect("the tree loads")
}

/// A struct with an optional wiped field, to read an absent one.
struct Token {
    value: Option<Zeroizing<String>>,
}

impl Codec for Token {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            value: reader.get("value")?,
        })
    }
}

#[test]
fn a_zeroizing_secret_reads_at_the_top_level_of_a_manager() {
    let manager = manager();

    let password = manager
        .get::<Secret<Zeroizing<String>>>("db.password")
        .expect("the password reads");

    assert_eq!(password.expose().as_str(), "hunter2");
}

#[test]
fn an_absent_zeroizing_value_is_absent_like_its_inner_type() {
    let empty = ConfigValue::Table(Vec::new());

    let token: Token = decode(&empty, &ResolverChain::empty()).expect("an absent option reads");
    let missing = Zeroizing::<String>::absent::<ResolverChain>("password")
        .expect_err("an absent string is missing");

    assert!(token.value.is_none());
    assert_eq!(missing.to_string(), "at 'password': missing value");
}
