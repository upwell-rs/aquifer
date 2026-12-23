//! The placeholder grammar and its inverse, `render_template`.

use super::*;
use crate::value::ConfigStr;

/// Source texts whose segments render back to exactly the same text.
const CANONICAL: &[&str] = &[
    "",
    "plain",
    "${HOST}",
    "${HOST:localhost}",
    "${HOST:}",
    "http://${host}:${port:8080}/x",
    "price: $5",
    "$",
    "a$",
    "$$${X}",
    "$${X}",
    "$$$",
    "${a{b}",
    "${URL:http://x?a=$b}",
    "\"quoted\" 'single' \\ \n\t ünïcødé 🦀",
];

#[test]
fn canonical_source_text_renders_back_unchanged() {
    for &source in CANONICAL {
        let (segments, _) = parse_template(source).expect("a valid template");

        assert_eq!(render_template(&segments), source, "{source:?}");
    }
}

#[test]
fn an_empty_text_parses_as_the_empty_literal() {
    let parsed = ConfigStr::parse("").expect("a valid template");

    assert_eq!(parsed, ConfigStr::literal(""));
    assert_eq!(parsed.to_source(), "");
    assert_eq!(parsed.as_literal(), Some(""));
}

#[test]
fn a_literal_dollar_that_would_start_a_placeholder_is_escaped() {
    let cases = [
        (vec![Segment::Literal("${X}".to_string())], "$${X}"),
        (vec![Segment::Literal("$$".to_string())], "$$$"),
        (
            vec![
                Segment::Literal("a$".to_string()),
                Segment::Placeholder(Placeholder {
                    key: "X".to_string(),
                    default: None,
                }),
            ],
            "a$$${X}",
        ),
        (
            vec![
                Segment::Literal("a$".to_string()),
                Segment::Literal("{b".to_string()),
            ],
            "a$${b",
        ),
    ];

    for (segments, expected) in cases {
        let rendered = render_template(&segments);

        assert_eq!(rendered, expected);
        assert_eq!(
            parse_template(&rendered).expect("a valid template").0,
            merge_literals(&segments),
            "{rendered:?}"
        );
    }
}

/// `segments` with adjacent literals joined, as parsing produces them.
fn merge_literals(segments: &[Segment]) -> Vec<Segment> {
    let mut merged: Vec<Segment> = Vec::new();

    for segment in segments {
        match (merged.last_mut(), segment) {
            (Some(Segment::Literal(previous)), Segment::Literal(text)) => previous.push_str(text),
            _ => merged.push(segment.clone()),
        }
    }

    merged
}
