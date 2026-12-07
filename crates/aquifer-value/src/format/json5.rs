//! JSON5, behind the `json5` feature.

use super::tree::Raw;
use super::{Format, FormatId, SyntaxError};
use crate::{ConfigValue, ParseError, ParseErrorKind};

/// JSON5 (`.json5`): JSON with comments, trailing commas, unquoted keys and single-quoted
/// strings.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json5;

impl Format for Json5 {
    const ID: FormatId = FormatId::new("json5");
    const EXTENSIONS: &'static [&'static str] = &["json5"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        let raw: Raw = json5::from_str(text).map_err(|error| {
            let syntax = match error.position() {
                Some(at) => SyntaxError::at(Self::ID, at.line + 1, at.column + 1),
                None => SyntaxError::new(Self::ID),
            };

            ParseErrorKind::Syntax(syntax)
        })?;

        raw.into_value()
    }
}
