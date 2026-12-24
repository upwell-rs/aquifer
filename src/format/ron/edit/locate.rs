//! The structure of a lexed RON document: its root value, and the tables a path walks through,
//! classified exactly as `parse::<Ron>` reads them.
//!
//! `ron` reads a map (`{ "key": … }`) and a struct with named fields (`Name(field: …)` or
//! `(field: …)`) as a table, sees through `Some(…)`, reads a number range as a table of `start`
//! and `end`, and reads everything else (tuples, `()`, `Name()`, unit names, scalars, sequences)
//! as something other than a table.

use std::ops::Range;

use aquifer_value::format::Raw;

use super::lex::{Kind, Token};

/// A value: the tokens from `first` up to, not including, `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Value {
    first: usize,
    end: usize,
}

/// How a table writes its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    /// `Name(field: …)` or `(field: …)`: identifiers.
    Struct,
    /// `{ "key": … }`: quoted keys, or scalars in their natural text.
    Map,
}

/// A table of the document and its entries, in document order.
#[derive(Debug)]
pub(super) struct Table {
    pub(super) style: Style,
    /// From the start of the value to the end of its opening bracket: `Name(`, `Some(`, `(` or
    /// `{`.
    pub(super) head: Range<usize>,
    /// The closing bracket.
    pub(super) close: Range<usize>,
    pub(super) entries: Vec<Entry>,
}

impl Table {
    /// The last entry named `name`; a document that opened holds each key once.
    pub(super) fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().rev().find(|entry| entry.name == name)
    }
}

/// One `key: value` of a table.
#[derive(Debug)]
pub(super) struct Entry {
    /// The key as `parse::<Ron>` reads it.
    pub(super) name: String,
    /// Where the key starts.
    pub(super) start: usize,
    pub(super) value: Value,
    /// The comma after the value, when there is one.
    pub(super) comma: Option<Range<usize>>,
}

impl Entry {
    /// Where the entry ends: after its comma, or after its value.
    pub(super) fn end(&self, document: &Structure<'_>) -> usize {
        self.comma
            .as_ref()
            .map_or_else(|| document.span(self.value).end, |comma| comma.end)
    }
}

/// What a value is, for a path that walks into it.
#[derive(Debug)]
pub(super) enum Node {
    Table(Table),
    /// A number range: a table to `parse::<Ron>`, but not one the editor writes into.
    Range,
    /// Anything that is not a table.
    Other,
}

/// The document is not shaped as the editor expects valid RON to be.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Malformed;

/// A lexed document, ready to be walked.
pub(super) struct Structure<'a> {
    text: &'a str,
    tokens: &'a [Token],
}

impl<'a> Structure<'a> {
    pub(super) fn new(text: &'a str, tokens: &'a [Token]) -> Self {
        Self { text, tokens }
    }

    /// The byte span of `value`.
    pub(super) fn span(&self, value: Value) -> Range<usize> {
        self.tokens[value.first].start..self.tokens[value.end - 1].end
    }

    /// The document's value after its `#![…]` attributes, or `None` when it has none.
    pub(super) fn root(&self) -> Result<Option<Value>, Malformed> {
        let mut at = 0;

        while self.is(at, Kind::Punct, "#") {
            if !self.is(at + 1, Kind::Punct, "!") || !self.is(at + 2, Kind::Open, "[") {
                return Err(Malformed);
            }

            at = self.closing(at + 2)? + 1;
        }

        if at == self.tokens.len() {
            return Ok(None);
        }

        Ok(Some(Value {
            first: at,
            end: self.value_end(at),
        }))
    }

    /// What `value` is.
    pub(super) fn node(&self, value: Value) -> Result<Node, Malformed> {
        let first = value.first;
        let token = self.tokens[first];
        let opens = first + 1 < value.end && self.is(first + 1, Kind::Open, "(");

        match token.kind {
            Kind::Open if self.text(first) == "{" => self.table(first, first, Style::Map),
            Kind::Open if self.is_struct(first) => self.table(first, first, Style::Struct),
            Kind::Ident if opens && self.is_struct(first + 1) => {
                self.table(first, first + 1, Style::Struct)
            }
            Kind::Ident if opens && self.text(first) == "Some" => {
                let inner = first + 2;

                if inner >= value.end || self.tokens[inner].kind == Kind::Close {
                    return Ok(Node::Other);
                }

                self.node(Value {
                    first: inner,
                    end: self.value_end(inner),
                })
            }
            Kind::Number | Kind::Range | Kind::Punct
                if self.tokens[first..value.end]
                    .iter()
                    .any(|token| token.kind == Kind::Range) =>
            {
                Ok(Node::Range)
            }
            _ => Ok(Node::Other),
        }
    }

    fn text(&self, index: usize) -> &'a str {
        &self.text[self.tokens[index].span()]
    }

    fn is(&self, index: usize, kind: Kind, text: &str) -> bool {
        self.tokens
            .get(index)
            .is_some_and(|token| token.kind == kind && self.text(index) == text)
    }

    fn kind(&self, index: usize) -> Option<Kind> {
        self.tokens.get(index).map(|token| token.kind)
    }

    /// Whether the `(` at `open` starts a struct with named fields, as `ron` decides it: its
    /// first token is an identifier followed by `:`.
    fn is_struct(&self, open: usize) -> bool {
        self.kind(open + 1) == Some(Kind::Ident) && self.kind(open + 2) == Some(Kind::Colon)
    }

    /// The end of the value starting at `first`: the next `,` or closing bracket outside
    /// brackets, or the end of the document.
    fn value_end(&self, first: usize) -> usize {
        self.scan(first, Kind::Comma)
    }

    /// The index of the first `stop` or closing bracket at the depth of `first`.
    fn scan(&self, first: usize, stop: Kind) -> usize {
        let mut depth = 0_usize;

        for (index, token) in self.tokens.iter().enumerate().skip(first) {
            match token.kind {
                Kind::Open => depth += 1,
                Kind::Close if depth == 0 => return index,
                Kind::Close => depth -= 1,
                kind if kind == stop && depth == 0 => return index,
                _ => {}
            }
        }

        self.tokens.len()
    }

    /// The bracket that closes the one at `open`.
    fn closing(&self, open: usize) -> Result<usize, Malformed> {
        let close = self.scan(open + 1, Kind::Close);

        match self.kind(close) {
            Some(Kind::Close) => Ok(close),
            _ => Err(Malformed),
        }
    }

    /// The table whose value starts at token `first` and whose entries open at `open`.
    fn table(&self, first: usize, open: usize, style: Style) -> Result<Node, Malformed> {
        let mut entries = Vec::new();
        let mut at = open + 1;

        loop {
            match self.kind(at) {
                Some(Kind::Close) => break,
                Some(_) => {}
                None => return Err(Malformed),
            }

            let entry = self.entry(at, style)?;

            at = match &entry.comma {
                Some(_) => entry.value.end + 1,
                None => entry.value.end,
            };
            entries.push(entry);
        }

        Ok(Node::Table(Table {
            style,
            head: self.tokens[first].start..self.tokens[open].end,
            close: self.tokens[at].span(),
            entries,
        }))
    }

    /// The entry whose key starts at token `first`.
    fn entry(&self, first: usize, style: Style) -> Result<Entry, Malformed> {
        let colon = match style {
            Style::Struct if self.kind(first) == Some(Kind::Ident) => first + 1,
            Style::Struct => return Err(Malformed),
            Style::Map => self.scan(first, Kind::Colon),
        };

        if colon == first || self.kind(colon) != Some(Kind::Colon) {
            return Err(Malformed);
        }

        let key = &self.text[self.tokens[first].start..self.tokens[colon - 1].end];
        let name = match style {
            Style::Struct => key.strip_prefix("r#").unwrap_or(key).to_string(),
            Style::Map => map_key(key)?,
        };
        let value = Value {
            first: colon + 1,
            end: self.value_end(colon + 1),
        };

        if value.end == value.first {
            return Err(Malformed);
        }

        let comma =
            (self.kind(value.end) == Some(Kind::Comma)).then(|| self.tokens[value.end].span());

        if comma.is_none() && self.kind(value.end) != Some(Kind::Close) {
            return Err(Malformed);
        }

        Ok(Entry {
            name,
            start: self.tokens[first].start,
            value,
            comma,
        })
    }
}

/// A map key as `parse::<Ron>` reads it: a plain string's text, or, for anything else (escapes,
/// raw strings, characters, numbers, booleans), the key `ron` itself reads from a map of one.
fn map_key(key: &str) -> Result<String, Malformed> {
    if let Some(plain) = key
        .strip_prefix('"')
        .and_then(|key| key.strip_suffix('"'))
        .filter(|inner| !inner.contains(['\\', '"']))
    {
        return Ok(plain.to_string());
    }

    match ron::from_str::<Raw>(&format!("{{{key}: ()}}")) {
        Ok(Raw::Table(mut entries)) if entries.len() == 1 => Ok(entries.remove(0).0),
        _ => Err(Malformed),
    }
}
