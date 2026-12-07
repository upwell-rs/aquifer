//! The lexer: tokens and their spans, past comments, strings and raw forms.

use super::super::lex::{Kind, LexError, lex};

/// The kind and text of every token of `text`.
fn tokens(text: &str) -> Vec<(Kind, &str)> {
    lex(text)
        .expect("the text lexes")
        .into_iter()
        .map(|token| (token.kind, &text[token.span()]))
        .collect()
}

#[test]
fn comments_are_skipped_nested_or_not() {
    let text = "// a ( line\n/* a /* nested ) */ block */ x /**/ // end";

    assert_eq!(tokens(text), vec![(Kind::Ident, "x")]);
}

#[test]
fn strings_hide_brackets_quotes_and_comments() {
    let cases = [
        (r#""a ) \" // b""#, Kind::Str),
        (r##"r#"a "( b"#"##, Kind::Str),
        (r#"r"a""#, Kind::Str),
        (r#"b"a)""#, Kind::Str),
        (r##"br#"a"#"##, Kind::Str),
        (r"')'", Kind::Char),
        (r"'\''", Kind::Char),
        (r"b'\n'", Kind::Char),
    ];

    for (text, kind) in cases {
        assert_eq!(tokens(text), vec![(kind, text)], "{text}");
    }
}

#[test]
fn identifiers_may_be_raw() {
    assert_eq!(
        tokens("r#type: r#my-key.x+1 _a"),
        vec![
            (Kind::Ident, "r#type"),
            (Kind::Colon, ":"),
            (Kind::Ident, "r#my-key.x+1"),
            (Kind::Ident, "_a"),
        ]
    );
}

#[test]
fn numbers_and_ranges_are_whole_tokens() {
    assert_eq!(
        tokens("0x1F 1_000 1.5e-3 .5 1u8 -2 1..3 ..=4"),
        vec![
            (Kind::Number, "0x1F"),
            (Kind::Number, "1_000"),
            (Kind::Number, "1.5e-3"),
            (Kind::Number, ".5"),
            (Kind::Number, "1u8"),
            (Kind::Punct, "-"),
            (Kind::Number, "2"),
            (Kind::Range, "1..3"),
            (Kind::Range, ".."),
            (Kind::Punct, "="),
            (Kind::Number, "4"),
        ]
    );
}

#[test]
fn the_header_is_punctuation_and_identifiers() {
    assert_eq!(
        tokens("#![enable(implicit_some)]"),
        vec![
            (Kind::Punct, "#"),
            (Kind::Punct, "!"),
            (Kind::Open, "["),
            (Kind::Ident, "enable"),
            (Kind::Open, "("),
            (Kind::Ident, "implicit_some"),
            (Kind::Close, ")"),
            (Kind::Close, "]"),
        ]
    );
}

#[test]
fn unclosed_text_is_an_error_at_its_start() {
    let cases = [
        ("a /* b", 2, "unclosed block comment"),
        ("a \"b", 2, "unclosed string"),
        ("a r#\"b\"", 2, "unclosed raw string"),
        ("a @", 2, "unexpected character"),
    ];

    for (text, offset, reason) in cases {
        assert_eq!(lex(text), Err(LexError { offset, reason }), "{text}");
    }
}
