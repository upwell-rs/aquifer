//! A parse error from `aquifer-value` as a [`TemplateError`], kind for kind, so every `?` on a
//! parse keeps compiling. An error inside a parsed tree is located at its leaf's dotted key.

use aquifer_value::{ParseError, ParseErrorKind};

use super::{TemplateError, TemplateErrorKind};

/// The equal [`TemplateErrorKind`], at the error's key when it has one and bare otherwise.
impl From<ParseError> for TemplateError {
    fn from(error: ParseError) -> Self {
        match error.key().map(str::to_string) {
            Some(key) => TemplateError::at(key, error.into_kind().into()),
            None => TemplateErrorKind::from(error.into_kind()).into(),
        }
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
