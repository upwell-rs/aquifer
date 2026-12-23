//! The `${key}` placeholder grammar: parsing a string into segments, and rendering them back.

use std::iter::Peekable;
use std::str::Chars;

use crate::error::{ParseError, ParseErrorKind};
use crate::value::{Placeholder, Segment, StrKind};

/// Parses a raw source string into placeholder segments, classified for the
/// deserializer.
///
/// Grammar (single pass, no regex): `${key}` and `${key:default}` are placeholders;
/// `$$` collapses to a literal `$` (so `$${X}` is the literal text `${X}`); a lone
/// `$` not followed by `{` is a literal `$`. An unterminated `${` is an error.
/// Nesting and recursive defaults are out of scope in v1. An empty text is one empty literal, as
/// [`ConfigStr::literal`](crate::ConfigStr::literal) builds it.
pub(crate) fn parse_template(raw: &str) -> Result<(Vec<Segment>, StrKind), ParseError> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut literal = String::new();
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '$' {
            literal.push(c);

            continue;
        }

        match chars.peek() {
            Some('$') => {
                literal.push('$');
                chars.next();
            }

            Some('{') => {
                chars.next();
                let placeholder = parse_placeholder(&mut chars)?;

                if !literal.is_empty() {
                    segments.push(Segment::Literal(std::mem::take(&mut literal)));
                }

                segments.push(Segment::Placeholder(placeholder));
            }

            _ => {
                literal.push('$');
            }
        }
    }

    if !literal.is_empty() || segments.is_empty() {
        segments.push(Segment::Literal(literal));
    }

    let kind = classify(&segments);

    Ok((segments, kind))
}

/// Reads the body of a placeholder after the opening `${`, up to and including the
/// closing `}`. The key runs to the first `:` (which begins the default) or `}`.
fn parse_placeholder(chars: &mut Peekable<Chars<'_>>) -> Result<Placeholder, ParseError> {
    let mut key = String::new();

    loop {
        let c = chars
            .next()
            .ok_or(ParseErrorKind::UnterminatedPlaceholder)?;

        if c == '}' {
            return Ok(Placeholder { key, default: None });
        }

        if c == ':' {
            let default = read_default(chars)?;

            return Ok(Placeholder {
                key,
                default: Some(default),
            });
        }

        key.push(c);
    }
}

/// Reads the inline default after a `:`, up to the closing `}`.
fn read_default(chars: &mut Peekable<Chars<'_>>) -> Result<String, ParseError> {
    let mut default = String::new();

    loop {
        let c = chars
            .next()
            .ok_or(ParseErrorKind::UnterminatedPlaceholder)?;

        if c == '}' {
            break;
        }

        default.push(c);
    }

    Ok(default)
}

/// Classifies parsed segments. A single literal is `Literal`; a
/// lone placeholder is `FullPlaceholder`; anything else is `Templated`.
fn classify(segments: &[Segment]) -> StrKind {
    match segments {
        [Segment::Literal(_)] => StrKind::Literal,
        [Segment::Placeholder(_)] => StrKind::FullPlaceholder,
        _ => StrKind::Templated,
    }
}

/// Renders segments back to the source text [`parse_template`] reads them from, the inverse of
/// parsing: a placeholder as `${key}` or `${key:default}`, and a literal `$` doubled wherever
/// the next character would otherwise start a placeholder or an escape (`{` or `$`, a
/// placeholder's own `$` included). Any other `$` stays as written, so `price: $5` renders as
/// itself.
pub(crate) fn render_template(segments: &[Segment]) -> String {
    let mut source = String::new();

    for (index, segment) in segments.iter().enumerate() {
        match segment {
            Segment::Literal(text) => {
                let following = match segments.get(index + 1) {
                    Some(Segment::Literal(next)) => next.chars().next(),
                    Some(Segment::Placeholder(_)) => Some('$'),
                    None => None,
                };

                push_literal(&mut source, text, following);
            }

            Segment::Placeholder(placeholder) => push_placeholder(&mut source, placeholder),
        }
    }

    source
}

/// Appends literal `text`, doubling each `$` that the next character (within `text`, or
/// `following` after it) would turn into a placeholder or an escape.
fn push_literal(source: &mut String, text: &str, following: Option<char>) {
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        let next = chars.peek().copied().or(following);

        if c == '$' && matches!(next, Some('$' | '{')) {
            source.push('$');
        }

        source.push(c);
    }
}

/// Appends `${key}` or `${key:default}`. Neither part needs escaping: a parsed key holds no
/// `:` or `}`, and a parsed default no `}`.
fn push_placeholder(source: &mut String, placeholder: &Placeholder) {
    source.push_str("${");
    source.push_str(&placeholder.key);

    if let Some(default) = &placeholder.default {
        source.push(':');
        source.push_str(default);
    }

    source.push('}');
}

#[cfg(test)]
mod tests;
