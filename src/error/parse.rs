//! A parse error from `aquifer-value` as a [`TemplateError`], kind for kind, so every `?` on a
//! parse keeps compiling and every message reads exactly as before.

use aquifer_value::{ParseError, ParseErrorKind};

use super::{TemplateError, TemplateErrorKind};

/// The equal [`TemplateErrorKind`], unlocated like every parse error.
impl From<ParseError> for TemplateError {
    fn from(error: ParseError) -> Self {
        TemplateError::Bare(error.into_kind().into())
    }
}

/// Each kind maps to the [`TemplateErrorKind`] of the same name and message.
impl From<ParseErrorKind> for TemplateErrorKind {
    fn from(kind: ParseErrorKind) -> Self {
        match kind {
            ParseErrorKind::UnterminatedPlaceholder => TemplateErrorKind::UnterminatedPlaceholder,
            ParseErrorKind::Syntax(syntax) => TemplateErrorKind::Syntax(syntax),
            ParseErrorKind::Message(message) => TemplateErrorKind::Message(message),
            other => TemplateErrorKind::Message(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
