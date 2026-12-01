//! Why a format cannot read a document, without the document's text.

use std::error::Error;
use std::fmt;

use crate::format::FormatId;

/// A document a [`Format`](crate::format::Format) parser rejected: the format, where in the
/// document, and, when the parser names it, a fixed description of what went wrong.
///
/// The error never holds the document's text. Parser messages quote the offending line or
/// value (`invalid value: string "hunter2"`), a config file commonly holds credentials, and
/// errors are logged, so a format keeps only the location and its own fixed description. The
/// parser's error is dropped rather than kept as a [`source`](std::error::Error::source), since
/// anything that prints the error chain would print its quote too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    format: FormatId,
    location: Option<Location>,
    reason: Option<&'static str>,
}

impl SyntaxError {
    /// A syntax error of `format`, with no location or description.
    pub fn new(format: FormatId) -> Self {
        Self {
            format,
            location: None,
            reason: None,
        }
    }

    /// The error at `location` in the document.
    #[must_use]
    pub fn with_location(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }

    /// The error with a fixed description of what went wrong, such as `"unclosed table"`: a
    /// `&'static str` the format names, never text taken from the document.
    #[must_use]
    pub fn with_reason(mut self, reason: &'static str) -> Self {
        self.reason = Some(reason);
        self
    }

    /// A syntax error of `format` at one-based `line` and `column`, with no location when the
    /// parser reports none (a 0).
    #[cfg(any(
        feature = "yaml",
        feature = "json",
        feature = "json5",
        feature = "ron",
        feature = "sonic-rs"
    ))]
    pub(in crate::format) fn at(format: FormatId, line: usize, column: usize) -> Self {
        let error = Self::new(format);

        match Location::new(line, column) {
            Some(location) => error.with_location(location),
            None => error,
        }
    }

    /// The format whose parser rejected the document.
    pub fn format(&self) -> FormatId {
        self.format
    }

    /// Where in the document the parser stopped, when it says.
    pub fn location(&self) -> Option<Location> {
        self.location
    }

    /// What went wrong, when the format can name it without quoting the document.
    pub fn reason(&self) -> Option<&'static str> {
        self.reason
    }
}

/// A position in a document: one-based line and column, the column counted in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Location {
    /// The line, starting at 1.
    pub line: usize,
    /// The column on that line, starting at 1.
    pub column: usize,
}

impl Location {
    /// The location of one-based `line` and `column`, or `None` when either is 0, which
    /// parsers use for an error with no position.
    pub fn new(line: usize, column: usize) -> Option<Self> {
        (line > 0 && column > 0).then_some(Self { line, column })
    }

    /// The location of the byte `offset` into `text`. An offset past the end, or inside a
    /// character, counts from the last character boundary before it.
    #[cfg(feature = "toml")]
    pub(in crate::format) fn of_offset(text: &str, offset: usize) -> Self {
        let mut end = offset.min(text.len());

        while !text.is_char_boundary(end) {
            end -= 1;
        }

        let before = &text[..end];
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);

        Self {
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}, column {}", self.line, self.column)
    }
}

/// `toml syntax error at line 1, column 2: unclosed table`, leaving out what the error lacks.
impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} syntax error", self.format)?;

        if let Some(location) = self.location {
            write!(f, " at {location}")?;
        }

        if let Some(reason) = self.reason {
            write!(f, ": {reason}")?;
        }

        Ok(())
    }
}

/// No source: the parser's error, which quotes the document, is not kept.
impl Error for SyntaxError {}
