//! JSON, behind the `json` feature.

pub use aquifer_value::format::json::Json;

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

/// JSON reads integers as `i64` or `u64` and has no infinite or NaN number (`serde_json` would
/// write them as `null`).
const LIMITS: Limits = Limits {
    null: true,
    ints: Ints::I64OrU64,
    non_finite: false,
    integral_floats: true,
    root_table: false,
};

impl Render for Json {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, serde_json::to_string_pretty)
    }
}

/// The syntax the editor reads and writes: strict JSON.
#[cfg(feature = "write")]
static DIALECT: Dialect = Dialect {
    format: Json::ID,
    limits: &LIMITS,
    json5: false,
};

/// Edits the document in place with `jsonc-parser`, as strict JSON, keeping its comments, key order
/// and layout.
#[cfg(feature = "write")]
impl Edit for Json {
    type Document = JsonDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        JsonDocument::open(text, &DIALECT)
    }
}
