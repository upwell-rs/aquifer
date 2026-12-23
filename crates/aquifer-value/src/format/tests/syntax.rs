//! A syntax error never quotes the document (#58): each built-in format reports where its parser
//! stopped, and a fixed reason where TOML has one, but no text of the document, in its message,
//! its source chain or its debug form.

use std::error::Error;

use crate::format::{ConfigFormats, Format, FormatError, FormatId, Location, parse};
use crate::{ConfigValue, ParseError, ParseErrorKind};

/// A secret-looking value planted on or beside each broken line.
pub(super) const PLANTED: &str = "hunter2-planted";

/// The syntax error `error` holds; fails when it is any other error.
pub(super) fn syntax_error(error: &ParseError) -> &FormatError {
    match error.kind() {
        ParseErrorKind::Syntax(syntax) => syntax,
        other => panic!("expected a syntax error, got {other:?}"),
    }
}

/// Asserts `F` rejects `document` with a syntax error that quotes nothing of it.
pub(super) fn assert_rejects_without_quoting<F: Format + ConfigFormats>(document: &str) {
    assert!(document.contains(PLANTED), "the case plants the value");

    let error = parse::<F>(document).expect_err("the document does not parse");

    let syntax = syntax_error(&error);
    assert_eq!(syntax.format(), F::ID, "{document}");
    assert!(syntax.source().is_none(), "{document:?} keeps a source");

    let mut current: Option<&dyn Error> = Some(&error);
    while let Some(link) = current {
        let shown = link.to_string();
        assert!(!shown.contains(PLANTED), "{document:?} is quoted: {shown}");

        current = link.source();
    }

    let debug = format!("{error:?}");
    assert!(!debug.contains(PLANTED), "{document:?} is quoted: {debug}");
}

/// Asserts `F` reads `document`, so a planted value is no reason to reject one.
fn assert_reads_the_planted_value<F: Format + ConfigFormats>(document: &str) {
    let parsed = parse::<F>(document).expect("the document parses");

    let ConfigValue::Table(entries) = parsed else {
        panic!("a table: {parsed:?}");
    };
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(
        entries[0].1,
        ConfigValue::parsed_str(PLANTED).expect("a literal")
    );
}

/// The location `F` reports for `document`. TOML's tests assert its message too, so they don't
/// use it.
#[cfg(any(
    feature = "yaml",
    feature = "json",
    feature = "sonic-rs",
    feature = "json5",
    feature = "ron"
))]
fn location_of<F: Format + ConfigFormats>(document: &str) -> Option<Location> {
    let error = parse::<F>(document).expect_err("the document does not parse");

    syntax_error(&error).location()
}

fn at(line: usize, column: usize) -> Option<Location> {
    Some(Location { line, column })
}

#[test]
fn a_syntax_error_reads_as_format_location_and_reason() {
    let location = Location { line: 3, column: 7 };

    let bare = FormatError::syntax(FormatId::new("fmt"));
    let full = FormatError::syntax(FormatId::new("fmt"))
        .with_location(location)
        .with_reason("unclosed table");

    assert_eq!(bare.to_string(), "fmt: syntax error");
    assert_eq!(
        full.to_string(),
        "fmt: syntax error at line 3, column 7: unclosed table"
    );
    assert_eq!(full.location(), Some(location));
    assert_eq!(full.reason(), Some("unclosed table"));
    assert!(full.source().is_none());
}

#[test]
fn a_zero_line_or_column_is_no_location() {
    assert_eq!(Location::new(0, 4), None);
    assert_eq!(Location::new(4, 0), None);
    assert_eq!(Location::new(2, 4), Some(Location { line: 2, column: 4 }));
}

#[cfg(feature = "toml")]
mod toml {
    use super::*;
    use crate::format::Toml;

    #[test]
    fn a_toml_syntax_error_quotes_nothing() {
        let documents = [
            format!("password = {PLANTED}\n"),
            format!("password = \"{PLANTED}\n"),
            format!("a = 1\npassword = \"{PLANTED}\" junk\n"),
            format!("password = \"{PLANTED}\\q\"\n"),
            format!("[{PLANTED}\n"),
            format!("password = \"{PLANTED}\"\npassword = \"x\"\n"),
        ];

        for document in &documents {
            assert_rejects_without_quoting::<Toml>(document);
        }
    }

    #[test]
    fn a_toml_document_with_the_planted_value_reads() {
        assert_reads_the_planted_value::<Toml>(&format!("password = \"{PLANTED}\"\n"));
    }

    #[test]
    fn a_toml_syntax_error_keeps_its_location_and_known_reason() {
        let error = parse::<Toml>("a = 1\n[unclosed\n").expect_err("the table is unclosed");

        let syntax = syntax_error(&error);
        assert_eq!(syntax.location(), at(2, 10));
        assert_eq!(syntax.reason(), Some("unclosed table"));
        assert_eq!(
            error.to_string(),
            "toml: syntax error at line 2, column 10: unclosed table"
        );
    }

    /// The overflow message comes from serde and quotes the number, so it has no fixed reason.
    #[test]
    fn a_toml_message_that_is_not_a_known_reason_is_dropped() {
        let error =
            parse::<Toml>("n = 99999999999999999999999\n").expect_err("the integer overflows");

        let syntax = syntax_error(&error);
        assert_eq!(syntax.location(), at(1, 5));
        assert_eq!(syntax.reason(), None);
        assert!(!error.to_string().contains("9999"), "{error}");
    }

    /// TOML integers are `i64`: a larger one could not be written back.
    #[test]
    fn a_toml_integer_past_i64_is_an_error_where_it_stands() {
        let largest = parse::<Toml>("n = 9223372036854775807\n").expect("`i64::MAX` reads");

        assert_eq!(
            largest,
            ConfigValue::Table(vec![(
                "n".to_string(),
                ConfigValue::Int(i128::from(i64::MAX))
            )])
        );

        for number in ["9223372036854775808", "18446744073709551615"] {
            let document = format!("ok = 1\n[t]\nn = [1, {number}]\n");
            let error = parse::<Toml>(&document).expect_err("the integer is past `i64`");

            assert_eq!(syntax_error(&error).location(), at(3, 9), "{number}");
            assert!(!error.to_string().contains(number), "{error}");
        }
    }

    #[test]
    fn a_byte_offset_counts_lines_and_characters() {
        let text = "a = 1\nb = \"åäö\" x\n";

        assert_eq!(
            Location::of_offset(text.as_bytes(), 0),
            Location { line: 1, column: 1 }
        );
        assert_eq!(
            Location::of_offset(text.as_bytes(), 6),
            Location { line: 2, column: 1 }
        );
        assert_eq!(
            Location::of_offset(text.as_bytes(), text.find(" x").expect("the junk")),
            Location {
                line: 2,
                column: 10
            }
        );
        assert_eq!(
            Location::of_offset(text.as_bytes(), 8),
            Location { line: 2, column: 3 }
        );
        assert_eq!(
            Location::of_offset(text.as_bytes(), text.len() + 5),
            Location { line: 3, column: 1 }
        );
        assert_eq!(
            Location::of_offset(text.as_bytes(), 12),
            Location { line: 2, column: 6 }
        );
    }
}

#[cfg(feature = "yaml")]
mod yaml {
    use super::*;
    use crate::format::Yaml;

    #[test]
    fn a_yaml_syntax_error_quotes_nothing() {
        let documents = [
            format!("password: !!int {PLANTED}\n"),
            format!("password: \"{PLANTED}\n"),
            format!("password: [{PLANTED}\n"),
            format!("password: {PLANTED}\n  bad: x\n"),
            format!("password: *{PLANTED}\n"),
        ];

        for document in &documents {
            assert_rejects_without_quoting::<Yaml>(document);
        }
    }

    #[test]
    fn a_yaml_document_with_the_planted_value_reads() {
        assert_reads_the_planted_value::<Yaml>(&format!("password: {PLANTED}\n"));
    }

    #[test]
    fn a_yaml_syntax_error_keeps_its_location() {
        assert_eq!(location_of::<Yaml>("a: 1\nb: x\n  c: y\n"), at(3, 4));
    }
}

#[cfg(feature = "json")]
mod json {
    use super::*;
    use crate::format::Json;

    #[test]
    fn a_json_syntax_error_quotes_nothing() {
        for document in json_documents() {
            assert_rejects_without_quoting::<Json>(&document);
        }
    }

    #[test]
    fn a_json_document_with_the_planted_value_reads() {
        assert_reads_the_planted_value::<Json>(&format!("{{\"password\": \"{PLANTED}\"}}"));
    }

    #[test]
    fn a_json_syntax_error_keeps_its_location() {
        assert_eq!(location_of::<Json>("{\n  \"a\": x\n}"), at(2, 8));
    }
}

#[cfg(feature = "sonic-rs")]
mod sonic {
    use super::*;
    use crate::format::SonicJson;

    #[test]
    fn a_sonic_syntax_error_quotes_nothing() {
        for document in json_documents() {
            assert_rejects_without_quoting::<SonicJson>(&document);
        }
    }

    #[test]
    fn a_sonic_document_with_the_planted_value_reads() {
        assert_reads_the_planted_value::<SonicJson>(&format!("{{\"password\": \"{PLANTED}\"}}"));
    }

    #[test]
    fn a_sonic_syntax_error_keeps_its_location() {
        assert_eq!(location_of::<SonicJson>("{\n  \"a\": x\n}"), at(2, 8));
    }
}

/// Broken JSON with the planted value on the broken line, for both JSON parsers.
#[cfg(any(feature = "json", feature = "sonic-rs"))]
fn json_documents() -> [String; 5] {
    [
        format!("{{\"password\": {PLANTED}}}"),
        format!("{{\"password\": \"{PLANTED}\""),
        format!("{{\"password\": \"{PLANTED}\\q\"}}"),
        format!("{{\"password\": 1{PLANTED}}}"),
        format!("{{\"password\": \"{PLANTED}\"}} trailing"),
    ]
}

#[cfg(feature = "json5")]
mod json5 {
    use super::*;
    use crate::format::Json5;

    #[test]
    fn a_json5_syntax_error_quotes_nothing() {
        let documents = [
            format!("{{password: {PLANTED}}}"),
            format!("{{password: '{PLANTED}'"),
            format!("{{password: 1{PLANTED}}}"),
            format!("{{password: '{PLANTED}'}} trailing"),
        ];

        for document in &documents {
            assert_rejects_without_quoting::<Json5>(document);
        }
    }

    #[test]
    fn a_json5_document_with_the_planted_value_reads() {
        assert_reads_the_planted_value::<Json5>(&format!("{{password: '{PLANTED}'}}"));
    }

    #[test]
    fn a_json5_syntax_error_keeps_its_location() {
        assert_eq!(location_of::<Json5>("{\n  a: x\n}"), at(2, 6));
    }
}

#[cfg(feature = "ron")]
mod ron {
    use super::*;
    use crate::format::Ron;

    #[test]
    fn a_ron_syntax_error_quotes_nothing() {
        let documents = [
            format!("#![enable({PLANTED})]\n(a: 1)"),
            format!("(password: b\"{PLANTED}\")"),
            format!("(password: {PLANTED})"),
            format!("(password: \"{PLANTED}\\q\")"),
            format!("(password: \"{PLANTED}\") trailing"),
        ];

        for document in &documents {
            assert_rejects_without_quoting::<Ron>(document);
        }
    }

    #[test]
    fn a_ron_document_with_the_planted_value_reads() {
        assert_reads_the_planted_value::<Ron>(&format!("(password: \"{PLANTED}\")"));
    }

    #[test]
    fn a_ron_syntax_error_keeps_its_location() {
        assert_eq!(location_of::<Ron>("(\n  a: 1\n  b 2\n)"), at(3, 3));
    }
}
