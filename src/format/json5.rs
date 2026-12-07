//! JSON5, behind the `json5` feature.

pub use aquifer_value::format::json5::Json5;

#[cfg(feature = "write")]
use super::edit::Dialect;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
#[cfg(feature = "write")]
use super::{Edit, JsonDocument};
use super::{Format, Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;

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
