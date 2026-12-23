//! A placeholder the parser cannot read names the dotted key of its leaf, in every format.

use crate::format::{ConfigFormats, Format, parse};
use crate::{ParseError, ParseErrorKind};

/// The error `F` gives for `document`, which must hold a malformed placeholder.
fn placeholder_error<F: Format + ConfigFormats>(document: &str) -> ParseError {
    let error = parse::<F>(document).expect_err("the placeholder is unterminated");

    assert!(
        matches!(error.kind(), ParseErrorKind::UnterminatedPlaceholder),
        "{error:?}"
    );

    error
}

/// Asserts a malformed placeholder at `db.url`, and one in the third element of `items`, are
/// reported at those keys.
fn assert_names_key<F: Format + ConfigFormats>(nested: &str, in_array: &str) {
    let nested = placeholder_error::<F>(nested);
    let in_array = placeholder_error::<F>(in_array);

    assert_eq!(nested.key(), Some("db.url"));
    assert_eq!(in_array.key(), Some("items[2].name"));
    assert_eq!(
        nested.to_string(),
        "at 'db.url': unterminated placeholder: expected '}' to close '${'"
    );
}

#[cfg(feature = "toml")]
#[test]
fn placeholder_error_names_key_in_toml() {
    assert_names_key::<crate::format::Toml>(
        "[db]\nurl = \"${a\"",
        "[[items]]\n[[items]]\n[[items]]\nname = \"${a\"",
    );
}

#[cfg(feature = "yaml")]
#[test]
fn placeholder_error_names_key_in_yaml() {
    assert_names_key::<crate::format::Yaml>(
        "db:\n  url: \"${a\"",
        "items:\n  - {}\n  - {}\n  - name: \"${a\"",
    );
}

#[cfg(feature = "json")]
#[test]
fn placeholder_error_names_key_in_json() {
    assert_names_key::<crate::format::Json>(
        r#"{"db": {"url": "${a"}}"#,
        r#"{"items": [{}, {}, {"name": "${a"}]}"#,
    );
}

#[cfg(feature = "sonic-rs")]
#[test]
fn placeholder_error_names_key_in_sonic_json() {
    assert_names_key::<crate::format::SonicJson>(
        r#"{"db": {"url": "${a"}}"#,
        r#"{"items": [{}, {}, {"name": "${a"}]}"#,
    );
}

#[cfg(feature = "json5")]
#[test]
fn placeholder_error_names_key_in_json5() {
    assert_names_key::<crate::format::Json5>(
        "{db: {url: '${a'}}",
        "{items: [{}, {}, {name: '${a'}]}",
    );
}

#[cfg(feature = "ron")]
#[test]
fn placeholder_error_names_key_in_ron() {
    assert_names_key::<crate::format::Ron>(
        "(db: (url: \"${a\"))",
        "(items: [(), (), (name: \"${a\")])",
    );
}

#[cfg(feature = "toml")]
#[test]
fn a_placeholder_in_a_top_level_array_is_named_by_its_index() {
    let error = placeholder_error::<crate::format::Toml>("a = [\"x\", \"${a\"]");

    assert_eq!(error.key(), Some("a[1]"));
}
