//! JSON, behind the `json` feature.

use super::tree::Raw;
use super::{Format, FormatId, SyntaxError};
use crate::{ConfigValue, ParseError, ParseErrorKind};

/// JSON (`.json`), parsed with `serde_json`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json;

impl Format for Json {
    const ID: FormatId = FormatId::new("json");
    const EXTENSIONS: &'static [&'static str] = &["json"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        let raw: Raw = serde_json::from_str(text).map_err(|error| {
            ParseErrorKind::Syntax(SyntaxError::at(Self::ID, error.line(), error.column()))
        })?;

        raw.into_value()
    }
}
