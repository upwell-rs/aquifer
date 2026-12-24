//! A document an editor cannot open is a syntax error whose source chain ends at the format's
//! error, which never quotes the text.

use std::error::Error;

use crate::format::{Edit, FormatError};

/// Asserts `F` refuses to open `text`, which plants a secret, without keeping or showing it.
fn assert_no_source<F: Edit>(text: &str) {
    let Err(error) = F::open(text) else {
        panic!("{} opens {text}", F::ID);
    };
    let syntax = error
        .source()
        .and_then(|source| source.downcast_ref::<FormatError>())
        .expect("the format's error is the source");
    let shown = format!("{error} {error:?}");

    assert_eq!(syntax.format(), F::ID);
    assert!(syntax.source().is_none(), "{}: {syntax:?}", F::ID);
    assert!(!shown.contains("hunter2"), "{shown}");
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_editor_error_has_no_source() {
    assert_no_source::<crate::Toml>("password = hunter2");
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_editor_error_has_no_source() {
    assert_no_source::<crate::Yaml>("password: [hunter2");
}

#[cfg(feature = "json")]
#[test]
fn a_json_editor_error_has_no_source() {
    assert_no_source::<crate::Json>("{\"password\": hunter2}");
}

#[cfg(feature = "json5")]
#[test]
fn a_json5_editor_error_has_no_source() {
    assert_no_source::<crate::Json5>("{password: hunter2}");
}

#[cfg(feature = "sonic-rs")]
#[test]
fn a_sonic_json_editor_error_has_no_source() {
    assert_no_source::<crate::SonicJson>("{\"password\": hunter2}");
}

/// A RON document is refused when the parser rejects it and when the lexer does.
#[cfg(feature = "ron")]
#[test]
fn a_ron_editor_error_has_no_source() {
    assert_no_source::<crate::Ron>("(password: \"hunter2)");
    assert_no_source::<crate::Ron>("(password: 1) /* hunter2");
}
