//! The serde tree shared by the JSON, JSON5, RON and sonic-rs formats.

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, MapDeserializer, U128Deserializer};

use crate::format::tree::Raw;
use crate::{ConfigValue, TemplateError, TemplateErrorKind};

#[test]
fn a_repeated_key_keeps_its_first_position_and_last_value() {
    let entries = vec![("a", 1_i64), ("b", 2), ("a", 3)];

    let raw = Raw::deserialize(MapDeserializer::<_, ValueError>::new(entries.into_iter()))
        .expect("a map reads");

    assert_eq!(
        raw,
        Raw::Table(vec![
            ("a".to_string(), Raw::Int(3)),
            ("b".to_string(), Raw::Int(2)),
        ])
    );
}

#[test]
fn an_integer_past_i128_is_an_error_without_its_value() {
    let error = Raw::deserialize(U128Deserializer::<ValueError>::new(u128::MAX))
        .expect_err("the integer does not fit");

    assert!(
        !error.to_string().contains(&u128::MAX.to_string()),
        "{error}"
    );
}

#[test]
fn an_integer_within_i128_reads_as_an_integer() {
    let raw = Raw::deserialize(U128Deserializer::<ValueError>::new(7)).expect("the integer fits");

    assert_eq!(raw, Raw::Int(7));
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

    let kind = match &error {
        TemplateError::Bare(kind) | TemplateError::At { kind, .. } => kind,
    };
    assert!(!matches!(kind, TemplateErrorKind::Syntax(_)), "{error:?}");
}
