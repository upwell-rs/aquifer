//! The reason of a failed parse comes from the tree or the format, never from the document's
//! text: a document that holds one of the tree's own reasons neither fakes nor hides one.

use serde::de::DeserializeOwned;
use serde::de::value::{Error as ValueError, MapDeserializer};

use super::reason_of;
use crate::format::{Decode, Format, FormatError, FormatId, parse};

const REPEATED: &str = "a table key is repeated";

#[cfg(any(feature = "yaml", feature = "ron"))]
const NULL: &str = "a table key is null";

/// Reads a table with a repeated key, and gives the error a reason of its own.
struct OwnReason;

impl Format for OwnReason {
    const ID: FormatId = FormatId::new("own-reason");
}

impl<T: DeserializeOwned> Decode<T> for OwnReason {
    fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
        repeated().map_err(|error| error.with_reason("the format's own reason"))
    }
}

/// Fails without reading the tree, after it parsed a rejected document with another format.
struct Nesting;

impl Format for Nesting {
    const ID: FormatId = FormatId::new("nesting");
}

impl<T: DeserializeOwned> Decode<T> for Nesting {
    fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
        assert!(
            parse::<OwnReason>("").is_err(),
            "the inner document repeats a key"
        );

        Err(FormatError::syntax(Self::ID).with_source(std::io::Error::other(REPEATED)))
    }
}

/// Asserts `F` rejects each document of `cases` for the reason beside it.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
fn assert_reasons<'a, F: Format + crate::format::ConfigFormats>(
    cases: impl IntoIterator<Item = (&'a str, Option<&'static str>)>,
) {
    for (document, reason) in cases {
        assert_eq!(reason_of::<F>(document), reason, "{document}");
    }
}

/// A table with the key `a` twice, read into a `T`.
fn repeated<T: DeserializeOwned>() -> Result<T, FormatError> {
    let entries = [("a", 1_i64), ("a", 2)].into_iter();

    T::deserialize(MapDeserializer::<_, ValueError>::new(entries))
        .map_err(|error| FormatError::data(OwnReason::ID).with_source(error))
}

#[test]
fn a_reason_the_format_gave_is_kept() {
    assert_eq!(reason_of::<OwnReason>(""), Some("the format's own reason"));
}

#[test]
fn a_rejection_does_not_reach_another_parse() {
    assert_eq!(reason_of::<Nesting>(""), None);
}

#[cfg(feature = "toml")]
#[test]
fn toml_text_does_not_decide_the_reason() {
    use crate::format::Toml;

    assert_reasons::<Toml>([
        (
            "a = \"a table key is repeated\" x",
            Some("unexpected key or value"),
        ),
        (
            "a = 1 a table key is null",
            Some("string values must be quoted"),
        ),
        (
            "\"a table key is null\" = 1\n\"a table key is null\" = 2",
            Some("duplicate key"),
        ),
        (
            "a = [\"\"\"\na table key is repeated\n\"\"\", 99999999999999999999999]",
            None,
        ),
        ("\"a table key is null\" = 99999999999999999999999", None),
    ]);
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_integer_past_i64_has_the_trees_reason() {
    let document = "a = [\"a table key is null\", 9223372036854775808]";

    assert_eq!(
        reason_of::<crate::format::Toml>(document),
        Some("an integer is too large")
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_text_does_not_decide_the_reason() {
    use crate::format::Yaml;

    assert_reasons::<Yaml>([
        ("a table key is repeated: !!int x", None),
        ("a: !!int 'a table key is null'", None),
        ("a: |\n  a table key is null\nb: *missing", None),
        ("a table key is repeated: {~: 1}", Some(NULL)),
        (
            "a table key is null: 1\na table key is null: 2",
            Some(REPEATED),
        ),
        (
            "a table key is null: 99999999999999999999",
            Some("an integer is too large"),
        ),
    ]);
}

/// Documents both JSON parsers and JSON5 reject, and the reason of each.
#[cfg(any(feature = "json", feature = "json5", feature = "sonic-rs"))]
const JSON: [(&str, Option<&str>); 4] = [
    (r#"{"a table key is repeated": x}"#, None),
    (r#"{"a": "a table key is null" x}"#, None),
    (r#"{"a": a table key is null}"#, None),
    (
        r#"{"a table key is null": 1, "a table key is null": 2}"#,
        Some(REPEATED),
    ),
];

#[cfg(feature = "json")]
#[test]
fn json_text_does_not_decide_the_reason() {
    assert_reasons::<crate::format::Json>(JSON);
}

#[cfg(feature = "sonic-rs")]
#[test]
fn sonic_json_text_does_not_decide_the_reason() {
    assert_reasons::<crate::format::SonicJson>(JSON);
}

#[cfg(feature = "json5")]
#[test]
fn json5_text_does_not_decide_the_reason() {
    let multi_line = ("{a: 'x\\\na table key is null' x}", None);

    assert_reasons::<crate::format::Json5>(JSON.into_iter().chain([multi_line]));
}

#[cfg(feature = "ron")]
#[test]
fn ron_text_does_not_decide_the_reason() {
    assert_reasons::<crate::format::Ron>([
        ("(a: \"a table key is repeated\" x)", None),
        ("(a: \"\na table key is null\n\", b 1)", None),
        ("(r#a table key is null: 1)", None),
        ("{\"a table key is repeated\": {(): 1}}", Some(NULL)),
        (
            "{\"a table key is null\": 1, \"a table key is null\": 2}",
            Some(REPEATED),
        ),
    ]);
}
