//! JSON5, behind the `json5` feature.

#[cfg(feature = "write")]
use super::edit::Dialect;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::tree::Raw;
#[cfg(feature = "write")]
use super::{Edit, JsonDocument};
use super::{Format, FormatId, Render, RenderError, SyntaxError};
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
        let raw: Raw = json5::from_str(text).map_err(|error| {
            let syntax = match error.position() {
                Some(at) => SyntaxError::at(Self::ID, at.line + 1, at.column + 1),
                None => SyntaxError::new(Self::ID),
            };

            TemplateErrorKind::Syntax(syntax)
        })?;

        raw.into_value()
    }
}

/// JSON5 reads integers as `i64` or `u64`, and writes null, `Infinity` and `NaN`. The `json5`
/// writer prints a float with no fraction as an integer, so such a float cannot round-trip.
const LIMITS: Limits = Limits {
    null: true,
    ints: Ints::I64OrU64,
    non_finite: true,
    integral_floats: false,
    root_table: false,
};

impl Render for Json5 {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, json5::to_string)
    }
}

/// The syntax the editor reads and writes: JSON5.
#[cfg(feature = "write")]
static DIALECT: Dialect = Dialect {
    format: Json5::ID,
    limits: &LIMITS,
    json5: true,
};

/// Edits the document in place with `jsonc-parser`, as JSON5, keeping its comments, key order
/// and layout.
#[cfg(feature = "write")]
impl Edit for Json5 {
    type Document = JsonDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        JsonDocument::open(text, &DIALECT)
    }
}
