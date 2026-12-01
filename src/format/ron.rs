//! RON (Rusty Object Notation), behind the `ron` feature.

use super::tree::Raw;
use super::{Format, FormatId};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::ConfigValue;

/// RON (`.ron`). A struct reads as a table of its fields; non-string map keys are written
/// in their natural text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ron;

impl Format for Ron {
    const ID: FormatId = FormatId::new("ron");
    const EXTENSIONS: &'static [&'static str] = &["ron"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let raw: Raw = ron::from_str(text).map_err(|e| TemplateErrorKind::Syntax(Box::new(e)))?;

        raw.into_value()
    }
}
