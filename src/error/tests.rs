//! No serde error message built by `TemplateError` quotes the input it rejected.

use std::collections::HashMap;

use serde::Deserialize;

use crate::{ConfigValue, MapResolver, ResolverChain, decode};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Fast,
    Safe,
}

#[derive(Debug, Deserialize)]
struct WithMode {
    #[allow(dead_code)]
    mode: Mode,
}

#[derive(Debug, Deserialize)]
struct Port {
    #[allow(dead_code)]
    port: u16,
}

/// A flattened field is buffered through `deserialize_any`, so serde rejects the buffered
/// string with its own `invalid_type` message rather than through aquifer's coercion.
#[derive(Debug, Deserialize)]
struct Flattened {
    #[serde(flatten)]
    #[allow(dead_code)]
    inner: Port,
}

crate::codec_via_serde!(WithMode, Flattened);

/// A one-key tree whose value is `${SECRET}`, and a resolver answering it with `hunter2`.
fn secret_at(key: &str) -> (ConfigValue, ResolverChain) {
    let template = ConfigValue::parsed_str("${SECRET}").expect("valid template");
    let tree = ConfigValue::Table(vec![(key.to_string(), template)]);
    let values: HashMap<String, String> = [("SECRET".to_string(), "hunter2".to_string())].into();

    (tree, ResolverChain(vec![Box::new(MapResolver(values))]))
}

#[test]
fn an_unknown_variant_is_reported_without_its_text() {
    let (tree, resolvers) = secret_at("mode");

    let error = decode::<WithMode>(&tree, &resolvers).expect_err("not a variant");

    assert_eq!(
        error.to_string(),
        "unknown variant, expected one of `fast`, `safe`"
    );
}

#[test]
fn an_invalid_type_is_reported_by_kind_without_the_value() {
    let (tree, resolvers) = secret_at("port");

    let error = decode::<Flattened>(&tree, &resolvers).expect_err("not a number");

    assert_eq!(error.to_string(), "invalid type: a string, expected u16");
}
