//! A parse error reads as its kind, and a syntax error is also its source.

use std::error::Error;

use crate::format::{FormatError, FormatId};
use crate::{ConfigStr, ParseError, ParseErrorKind};

#[test]
fn an_unterminated_placeholder_names_the_missing_brace() {
    let error = ConfigStr::parse("${a").expect_err("the placeholder is unterminated");

    assert!(
        matches!(error.kind(), ParseErrorKind::UnterminatedPlaceholder),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "unterminated placeholder: expected '}' to close '${'"
    );
    assert!(error.source().is_none());
}

#[test]
fn a_syntax_error_reads_as_itself_and_is_the_source() {
    let error = ParseError::from(FormatError::syntax(FormatId::new("fmt")));

    let source = error
        .source()
        .and_then(|source| source.downcast_ref::<FormatError>())
        .expect("the format's error is the source");

    assert_eq!(error.to_string(), "fmt: syntax error");
    assert_eq!(source.to_string(), "fmt: syntax error");
}

/// A parser's error quotes the document, so converting a format's error drops it.
#[test]
fn a_format_error_loses_its_source() {
    let quoting = std::io::Error::other("hunter2");
    let format_error = FormatError::syntax(FormatId::new("fmt")).with_source(quoting);

    let error = ParseError::from(format_error);

    let ParseErrorKind::Syntax(syntax) = error.kind() else {
        panic!("a syntax error: {error:?}");
    };
    assert!(syntax.source().is_none());
    assert!(!format!("{error:?}").contains("hunter2"));
}

#[test]
fn a_message_reads_as_itself() {
    let error = ParseError::from(ParseErrorKind::Message("no such number".to_string()));

    assert_eq!(error.to_string(), "no such number");
    assert!(matches!(error.into_kind(), ParseErrorKind::Message(_)));
}

#[test]
fn a_keyed_error_reads_at_its_key_and_keeps_its_kind() {
    let error = ParseError::from(ParseErrorKind::UnterminatedPlaceholder)
        .under_key("name")
        .under_index(2)
        .under_key("items");

    assert_eq!(error.key(), Some("items[2].name"));
    assert_eq!(
        error.to_string(),
        "at 'items[2].name': unterminated placeholder: expected '}' to close '${'"
    );
    assert!(matches!(
        error.into_kind(),
        ParseErrorKind::UnterminatedPlaceholder
    ));
}

#[test]
fn an_unkeyed_error_has_no_key() {
    let error = ConfigStr::parse("${a").expect_err("the placeholder is unterminated");

    assert_eq!(error.key(), None);
}
