//! The serde tree shared by every format.

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, MapDeserializer, U128Deserializer};

use crate::format::tree::Raw;
use crate::{ConfigValue, ParseErrorKind};

#[test]
fn a_table_keeps_its_keys_in_document_order() {
    let entries = vec![("b", 1_i64), ("a", 2)];

    let raw = Raw::deserialize(MapDeserializer::<_, ValueError>::new(entries.into_iter()))
        .expect("a map reads");

    assert_eq!(
        raw,
        Raw::Table(vec![
            ("b".to_string(), Raw::Int(1)),
            ("a".to_string(), Raw::Int(2)),
        ])
    );
}

#[test]
fn a_repeated_key_is_an_error() {
    let entries = vec![("a", 1_i64), ("b", 2), ("a", 3)];

    let error = Raw::deserialize(MapDeserializer::<_, ValueError>::new(entries.into_iter()))
        .expect_err("`a` is repeated");

    assert_eq!(error.to_string(), "a table key is repeated");
}

#[test]
fn an_integer_past_u64_is_an_error_without_its_value() {
    let past = u128::from(u64::MAX) + 1;

    let error = Raw::deserialize(U128Deserializer::<ValueError>::new(past))
        .expect_err("the integer does not fit");

    assert!(!error.to_string().contains(&past.to_string()), "{error}");
}

#[test]
fn an_integer_within_u64_reads_as_an_integer() {
    let raw = Raw::deserialize(U128Deserializer::<ValueError>::new(u128::from(u64::MAX)))
        .expect("the integer fits");

    assert_eq!(raw, Raw::Int(i128::from(u64::MAX)));
}

#[test]
fn a_string_leaf_is_parsed_for_placeholders_after_the_document() {
    let raw = Raw::deserialize(
        "${a}".into_deserializer() as serde::de::value::StrDeserializer<'_, ValueError>
    )
    .expect("a string reads");

    let value = raw.into_value().expect("a valid template");

    assert_eq!(
        value,
        ConfigValue::parsed_str("${a}").expect("a valid template")
    );
}

#[test]
fn an_invalid_template_is_a_template_error_not_a_syntax_error() {
    let raw = Raw::Array(vec![Raw::Str("${unclosed".to_string())]);

    let error = raw.into_value().expect_err("the template is invalid");

    assert!(
        !matches!(error.kind(), ParseErrorKind::Syntax(_)),
        "{error:?}"
    );
}
