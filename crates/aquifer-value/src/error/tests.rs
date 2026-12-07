//! A parse error reads as its kind, and a syntax error is also its source.

use std::error::Error;

use crate::format::{FormatId, SyntaxError};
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
    let syntax = SyntaxError::new(FormatId::new("fmt"));

    let error = ParseError::from(ParseErrorKind::Syntax(syntax.clone()));

    assert_eq!(error.to_string(), "fmt syntax error");
    assert_eq!(
        error
            .source()
            .and_then(|source| source.downcast_ref::<SyntaxError>()),
        Some(&syntax)
    );
}

#[test]
fn a_message_reads_as_itself() {
    let error = ParseError::from(ParseErrorKind::Message("no such number".to_string()));

    assert_eq!(error.to_string(), "no such number");
    assert!(matches!(error.into_kind(), ParseErrorKind::Message(_)));
}
