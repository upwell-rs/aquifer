//! Why text could not be parsed into a tree.

use thiserror::Error;

use crate::format::SyntaxError;

/// Text a [`Format`](crate::format::Format) or [`ConfigStr::parse`](crate::ConfigStr::parse)
/// could not read. Like every error here, it never quotes the text, which may hold credentials.
#[derive(Debug, Error)]
#[error(transparent)]
pub struct ParseError {
    #[from]
    kind: ParseErrorKind,
}

impl ParseError {
    /// What went wrong.
    pub fn kind(&self) -> &ParseErrorKind {
        &self.kind
    }

    /// What went wrong, by value.
    pub fn into_kind(self) -> ParseErrorKind {
        self.kind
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
    /// format has one, never the text itself. The [`SyntaxError`] is also the source, so a
    /// caller walking the chain finds it.
    #[error("{0}")]
    Syntax(#[source] SyntaxError),

    /// Any other failure, described without quoting the text.
    #[error("{0}")]
    Message(String),
}

#[cfg(test)]
mod tests;
