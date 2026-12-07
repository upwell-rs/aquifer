//! RON (Rusty Object Notation), behind the `ron` feature.

use super::tree::Raw;
use super::{Format, FormatId, SyntaxError};
use crate::{ConfigValue, ParseError, ParseErrorKind};

/// RON (`.ron`). A struct reads as a table of its fields; non-string map keys are written
/// in their natural text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ron;

impl Format for Ron {
    const ID: FormatId = FormatId::new("ron");
    const EXTENSIONS: &'static [&'static str] = &["ron"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        let raw: Raw = ron::from_str(text).map_err(|error| {
            let at = error.span.start;

            ParseErrorKind::Syntax(SyntaxError::at(Self::ID, at.line, at.col))
        })?;

        raw.into_value()
    }
}
