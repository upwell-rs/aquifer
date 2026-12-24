//! A parse error reads the same as the template error it becomes.

use std::error::Error;

use crate::format::{FormatError, FormatId};
use crate::{ConfigStr, ParseError, ParseErrorKind, TemplateError, TemplateErrorKind};

#[test]
fn an_unterminated_placeholder_keeps_its_kind_and_message() {
    let parsed = ConfigStr::parse("${a").expect_err("the placeholder is unterminated");
    let message = parsed.to_string();

    let error = TemplateError::from(parsed);

    assert!(matches!(error, TemplateError::Bare(_)), "{error:?}");
    assert!(
        matches!(error.kind(), TemplateErrorKind::UnterminatedPlaceholder),
        "{error:?}"
    );
    assert_eq!(error.to_string(), message);
    assert_eq!(
        error.to_string(),
        "unterminated placeholder: expected '}' to close '${'"
    );
}

#[test]
fn a_syntax_error_keeps_its_kind_message_and_source() {
    let syntax = FormatError::syntax(FormatId::new("fmt"));
    let parsed = ParseError::from(ParseErrorKind::Syntax(syntax));
    let message = parsed.to_string();

    let error = TemplateError::from(parsed);

    assert!(matches!(error, TemplateError::Bare(_)), "{error:?}");
    assert!(
        matches!(error.kind(), TemplateErrorKind::Syntax(kept) if kept.format() == FormatId::new("fmt")),
        "{error:?}"
    );
    assert_eq!(error.to_string(), message);
    assert_eq!(
        error
            .source()
            .and_then(|source| source.downcast_ref::<FormatError>())
            .map(ToString::to_string),
        Some(message)
    );
}

/// A parser's error quotes the document, so the chain of a template error ends at the format's.
#[test]
fn a_syntax_error_of_a_format_has_no_source_below_it() {
    let quoting = std::io::Error::other("hunter2");
    let format_error = FormatError::syntax(FormatId::new("fmt")).with_source(quoting);

    let error = TemplateError::from(ParseError::from(format_error));

    let source = error.source().expect("the format's error is the source");
    assert!(source.source().is_none());
    assert!(!format!("{error:?}").contains("hunter2"), "{error:?}");
}

#[test]
fn a_message_keeps_its_kind_and_text() {
    let parsed = ParseError::from(ParseErrorKind::Message("no such number".to_string()));

    let error = TemplateError::from(parsed);

    assert!(matches!(error, TemplateError::Bare(_)), "{error:?}");
    assert!(
        matches!(error.kind(), TemplateErrorKind::Message(text) if text == "no such number"),
        "{error:?}"
    );
    assert_eq!(error.to_string(), "no such number");
}

#[cfg(feature = "toml")]
#[test]
fn a_keyed_parse_error_is_located_at_its_key() {
    use crate::format::{Toml, parse};

    let parsed = parse::<Toml>("[db]\nurl = \"${a\"").expect_err("the placeholder is unterminated");

    let error = TemplateError::from(parsed);

    assert!(
        matches!(&error, TemplateError::At { path, .. } if path == "db.url"),
        "{error:?}"
    );
    assert!(
        matches!(error.kind(), TemplateErrorKind::UnterminatedPlaceholder),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "at 'db.url': unterminated placeholder: expected '}' to close '${'"
    );
}
