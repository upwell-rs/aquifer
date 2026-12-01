//! JSON, behind the `json` feature.

use super::tree::Raw;
use super::{Format, FormatId};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::ConfigValue;

/// JSON (`.json`), parsed with `serde_json`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json;

impl Format for Json {
    const ID: FormatId = FormatId::new("json");
    const EXTENSIONS: &'static [&'static str] = &["json"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let raw: Raw =
            serde_json::from_str(text).map_err(|e| TemplateErrorKind::Syntax(Box::new(e)))?;

        raw.into_value()
    }
}
