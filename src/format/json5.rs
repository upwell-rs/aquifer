//! JSON5, behind the `json5` feature.

use super::tree::Raw;
use super::{Format, FormatId};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::ConfigValue;

/// JSON5 (`.json5`): JSON with comments, trailing commas, unquoted keys and single-quoted
/// strings.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json5;

impl Format for Json5 {
    const ID: FormatId = FormatId::new("json5");
    const EXTENSIONS: &'static [&'static str] = &["json5"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let raw: Raw = json5::from_str(text).map_err(|e| TemplateErrorKind::Syntax(Box::new(e)))?;

        raw.into_value()
    }
}
