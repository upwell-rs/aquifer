//! Static trees and their conversion to `ConfigValue`.

use super::*;
use crate::StrKind;

const LEAVES: [&str; 4] = [
    "${HOME}/x",
    "${PORT:8080}",
    "$${NOT_A_PLACEHOLDER}",
    "plain",
];

const TREE: StaticValue = StaticValue::Table(&[
    ("enabled", StaticValue::Bool(true)),
    ("escaped", StaticValue::Str(LEAVES[2])),
    ("home", StaticValue::Str(LEAVES[0])),
    (
        "items",
        StaticValue::Array(&[StaticValue::Int(1), StaticValue::Str(LEAVES[3])]),
    ),
    ("port", StaticValue::Str(LEAVES[1])),
    ("ratio", StaticValue::Float(0.5)),
    (
        "server",
        StaticValue::Table(&[
            ("big", StaticValue::Int(-9_007_199_254_740_993)),
            ("host", StaticValue::Str(LEAVES[3])),
        ]),
    ),
]);

#[cfg(feature = "toml")]
#[test]
fn to_value_matches_runtime_parse() {
    use crate::format::{Toml, parse};

    let document = r#"
        enabled = true
        escaped = "$${NOT_A_PLACEHOLDER}"
        home = "${HOME}/x"
        items = [1, "plain"]
        port = "${PORT:8080}"
        ratio = 0.5

        [server]
        big = -9007199254740993
        host = "plain"
    "#;

    let parsed = parse::<Toml>(document).expect("the document parses");

    assert_eq!(TREE.to_value(), parsed);
}

#[test]
fn str_round_trips_to_source() {
    for source in LEAVES {
        let parsed = ConfigStr::parse(source).expect("a valid template");

        assert_eq!(parsed.to_source(), source);
    }
}

#[test]
fn to_value_keeps_the_kind_of_each_string() {
    let value = TREE.to_value();

    let home = value.get_path("home").expect("home is set");
    let escaped = value.get_path("escaped").expect("escaped is set");
    let port = value.get_path("port").expect("port is set");

    assert!(matches!(home, ConfigValue::Str(text) if text.kind() == StrKind::Templated));
    assert!(matches!(port, ConfigValue::Str(text) if text.is_full_placeholder()));
    assert!(
        matches!(escaped, ConfigValue::Str(text) if text.as_literal() == Some("${NOT_A_PLACEHOLDER}"))
    );
}

#[test]
fn an_invalid_template_is_its_literal_text() {
    let value = StaticValue::Str("${unterminated").to_value();

    assert!(
        matches!(value, ConfigValue::Str(ref text) if text.as_literal() == Some("${unterminated")),
        "{value:?}"
    );
}

#[test]
fn an_empty_str_is_the_empty_literal() {
    let value = StaticValue::Str("").to_value();

    assert_eq!(value, ConfigValue::Str(ConfigStr::literal("")));
}

#[test]
fn scalars_map_to_the_variant_of_the_same_name() {
    let cases = [
        (StaticValue::Null, ConfigValue::Null),
        (StaticValue::Bool(false), ConfigValue::Bool(false)),
        (StaticValue::Int(i128::MAX), ConfigValue::Int(i128::MAX)),
        (StaticValue::Float(1.5), ConfigValue::Float(1.5)),
        (StaticValue::Array(&[]), ConfigValue::Array(Vec::new())),
        (StaticValue::Table(&[]), ConfigValue::Table(Vec::new())),
    ];

    for (static_value, expected) in cases {
        assert_eq!(static_value.to_value(), expected, "{static_value:?}");
    }
}
