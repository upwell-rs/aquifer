use std::collections::BTreeMap;

use serde::Serialize;
use serde::ser::Error as _;

use super::*;

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn literal(text: &str) -> ConfigValue {
    ConfigValue::Str(ConfigStr::literal(text))
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Light,
    Dark,
    Custom(String),
    Pair(u8, u8),
    Named { hue: u16 },
}

#[derive(Serialize)]
struct Appearance {
    mode: Mode,
    scale: f32,
    theme: Option<String>,
    tags: Vec<&'static str>,
}

#[test]
fn scalars_become_their_leaves() {
    assert_eq!(to_value(&true).ok(), Some(ConfigValue::Bool(true)));
    assert_eq!(to_value(&-7_i8).ok(), Some(ConfigValue::Int(-7)));
    assert_eq!(
        to_value(&u64::MAX).ok(),
        Some(ConfigValue::Int(u64::MAX.into()))
    );
    assert_eq!(to_value(&i128::MIN).ok(), Some(ConfigValue::Int(i128::MIN)));
    assert_eq!(to_value(&0.1_f32).ok(), Some(ConfigValue::Float(0.1)));
    assert_eq!(to_value(&2.5_f64).ok(), Some(ConfigValue::Float(2.5)));
    assert_eq!(to_value(&'x').ok(), Some(literal("x")));
    assert_eq!(to_value(&()).ok(), Some(ConfigValue::Null));
    assert_eq!(to_value(&None::<u8>).ok(), Some(ConfigValue::Null));
    assert_eq!(to_value(&Some(3_u8)).ok(), Some(ConfigValue::Int(3)));
}

#[test]
fn a_string_is_a_literal_even_when_it_looks_like_a_placeholder() {
    let value = to_value("${HOME}/themes").expect("a string serializes");

    let ConfigValue::Str(text) = &value else {
        panic!("expected a string leaf, got {value:?}");
    };

    assert!(!text.is_full_placeholder());
    assert_eq!(text.as_literal(), Some("${HOME}/themes"));
    assert_eq!(text.to_source(), "$${HOME}/themes");
}

#[test]
fn structs_and_enums_take_serdes_default_representation() {
    let appearance = Appearance {
        mode: Mode::Dark,
        scale: 1.5,
        theme: None,
        tags: vec!["a", "b"],
    };
    let expected = table(vec![
        ("mode", literal("dark")),
        ("scale", ConfigValue::Float(1.5)),
        ("theme", ConfigValue::Null),
        ("tags", ConfigValue::Array(vec![literal("a"), literal("b")])),
    ]);

    assert_eq!(to_value(&appearance).ok(), Some(expected));
    assert_eq!(to_value(&Mode::Light).ok(), Some(literal("light")));
    assert_eq!(
        to_value(&Mode::Custom("solar".to_string())).ok(),
        Some(table(vec![("custom", literal("solar"))]))
    );
    assert_eq!(
        to_value(&Mode::Pair(1, 2)).ok(),
        Some(table(vec![(
            "pair",
            ConfigValue::Array(vec![ConfigValue::Int(1), ConfigValue::Int(2)])
        )]))
    );
    assert_eq!(
        to_value(&Mode::Named { hue: 120 }).ok(),
        Some(table(vec![(
            "named",
            table(vec![("hue", ConfigValue::Int(120))])
        )]))
    );
}

#[test]
fn map_keys_are_strings_integers_or_bools() {
    let numbered = BTreeMap::from([(1_u8, "one"), (2, "two")]);
    let flags = BTreeMap::from([(true, 1_u8)]);
    let tuple_keys = BTreeMap::from([((1_u8, 2_u8), "pair")]);

    assert_eq!(
        to_value(&numbered).ok(),
        Some(table(vec![("1", literal("one")), ("2", literal("two"))]))
    );
    assert_eq!(
        to_value(&flags).ok(),
        Some(table(vec![("true", ConfigValue::Int(1))]))
    );
    assert!(to_value(&tuple_keys).is_err());
}

#[test]
fn bytes_and_tuples_become_arrays() {
    let bytes = serde_bytes_like(&[1, 2]);

    assert_eq!(
        to_value(&bytes).ok(),
        Some(ConfigValue::Array(vec![
            ConfigValue::Int(1),
            ConfigValue::Int(2)
        ]))
    );
    assert_eq!(
        to_value(&(1_u8, "a")).ok(),
        Some(ConfigValue::Array(vec![ConfigValue::Int(1), literal("a")]))
    );
}

#[test]
fn an_unrepresentable_value_fails_without_a_message() {
    let error = to_value(&u128::MAX).expect_err("u128::MAX is past i128");
    let custom = ToValueError::custom("the secret was s3cr3t");

    assert!(!error.to_string().contains(&u128::MAX.to_string()));
    assert!(!custom.to_string().contains("s3cr3t"));
}

/// A value serde writes with `serialize_bytes`.
fn serde_bytes_like(bytes: &[u8]) -> impl Serialize + '_ {
    struct Bytes<'a>(&'a [u8]);

    impl Serialize for Bytes<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_bytes(self.0)
        }
    }

    Bytes(bytes)
}
