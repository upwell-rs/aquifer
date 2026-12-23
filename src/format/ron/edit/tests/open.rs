//! Opening a document: what reads as RON opens, and what does not is the reader's error.

use crate::TemplateError;
use crate::TemplateErrorKind;
use crate::format::{Edit, Format, Ron};

#[test]
fn a_document_that_does_not_parse_is_a_syntax_error() {
    for text in [
        "(a: \"unclosed)",
        "(a: 1",
        "(a: 1) trailing",
        "#![enable(nonsense)] (a: 1)",
    ] {
        let Err(error) = Ron::open(text) else {
            panic!("{text} is not RON");
        };

        assert!(
            matches!(&error, TemplateError::Bare(kind) if matches!(&**kind, TemplateErrorKind::Syntax(syntax) if syntax.format() == Ron::ID)),
            "{text}: {error:?}"
        );
    }
}

#[test]
fn a_document_with_a_repeated_key_does_not_open() {
    for text in [
        "(b: 1, a: 2, a: 3)",
        "(a: 1, b: 2, a: 3)",
        "(\n    a: 1,\n    a: 2,\n)",
        "(a: 1, a: 2)",
    ] {
        let Err(error) = Ron::open(text) else {
            panic!("{text} repeats a key");
        };

        assert!(
            matches!(&error, TemplateError::Bare(kind) if matches!(&**kind, TemplateErrorKind::Syntax(syntax) if syntax.reason() == Some("a table key is repeated"))),
            "{text}: {error:?}"
        );
    }
}

#[test]
fn a_document_without_a_value_opens_empty() {
    for text in [
        "",
        " \n",
        "// only a comment",
        "/* a */ #![enable(implicit_some)]",
    ] {
        let document = Ron::open(text).expect("an empty document");

        assert_eq!(
            crate::format::Document::finish(document).expect("the text"),
            text
        );
    }
}
