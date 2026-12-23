//! Why text could not be parsed into a tree.

use std::error::Error;
use std::fmt;

use thiserror::Error;

use crate::format::FormatError;

/// Text a [`Format`](crate::format::Format) or [`ConfigStr::parse`](crate::ConfigStr::parse)
/// could not read, and, for a string leaf of a parsed tree, the dotted key of that leaf. Like
/// every error here, it never quotes the text, which may hold credentials.
#[derive(Debug)]
pub struct ParseError {
    kind: Box<ParseErrorKind>,
    key: Option<String>,
}

impl ParseError {
    /// What went wrong.
    pub fn kind(&self) -> &ParseErrorKind {
        &self.kind
    }

    /// What went wrong, by value.
    pub fn into_kind(self) -> ParseErrorKind {
        *self.kind
    }

    /// The dotted key of the leaf that failed, such as `db.url` or `items[2].name`, when the
    /// error comes from a value inside a parsed tree. A whole-document syntax error, and a
    /// string parsed on its own, have none.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }
}

/// Keying an error while a format walks its tree, from the leaf up.
impl ParseError {
    /// The error as seen from the table entry `key`, the error's key nested under it.
    #[must_use]
    pub(crate) fn under_key(self, key: &str) -> Self {
        let key = match self.key.as_deref() {
            None => key.to_string(),
            Some(below) if below.starts_with('[') => format!("{key}{below}"),
            Some(below) => format!("{key}.{below}"),
        };

        self.with_key(key)
    }

    /// The error as seen from the array element `index`, the error's key nested under it.
    #[must_use]
    pub(crate) fn under_index(self, index: usize) -> Self {
        let key = match self.key.as_deref() {
            None => format!("[{index}]"),
            Some(below) if below.starts_with('[') => format!("[{index}]{below}"),
            Some(below) => format!("[{index}].{below}"),
        };

        self.with_key(key)
    }

    /// The error with `key` in place of its own.
    fn with_key(self, key: String) -> Self {
        Self {
            kind: self.kind,
            key: Some(key),
        }
    }
}

/// An unkeyed error of `kind`.
impl From<ParseErrorKind> for ParseError {
    fn from(kind: ParseErrorKind) -> Self {
        Self {
            kind: Box::new(kind),
            key: None,
        }
    }
}

/// An unkeyed syntax error, without the parser's error.
impl From<FormatError> for ParseError {
    fn from(error: FormatError) -> Self {
        ParseErrorKind::from(error).into()
    }
}

/// The kind's message, after `at '<key>': ` when the error has a key.
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(key) = &self.key {
            write!(f, "at '{key}': ")?;
        }

        fmt::Display::fmt(&self.kind, f)
    }
}

/// The kind's source: a [`FormatError`] for a syntax error, otherwise none.
impl Error for ParseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.kind.source()
    }
}

/// The ways text can fail to parse.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// A `${` with no `}` closing it.
    #[error("unterminated placeholder: expected '}}' to close '${{'")]
    UnterminatedPlaceholder,

    /// A format parser rejected the source text: where, and a fixed description when the
    /// format has one, never the text itself. The [`FormatError`] is also the source, so a
    /// caller walking the chain finds it.
    #[error("{0}")]
    Syntax(#[source] FormatError),

    /// Any other failure, described without quoting the text.
    #[error("{0}")]
    Message(String),
}

/// The one way a parser's failure becomes an error here. A parser's message quotes the document,
/// which commonly holds credentials, and errors are logged, so the parser's error is dropped
/// rather than kept as a source: only the location and a fixed reason stay.
impl From<FormatError> for ParseErrorKind {
    fn from(error: FormatError) -> Self {
        Self::Syntax(error.without_source())
    }
}

#[cfg(test)]
mod tests;
