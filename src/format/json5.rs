//! JSON5, behind the `json5` feature.

pub use aquifer_value::format::json5::Json5;

#[cfg(feature = "write")]
use super::edit::Dialect;
#[cfg(feature = "write")]
use super::render::limits::Limits;
use super::render::node::render_as;
#[cfg(feature = "write")]
use super::{Edit, Format, JsonDocument};
use super::{Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;

/// What [`Json5`] can write, for its editor.
#[cfg(feature = "write")]
const LIMITS: Limits = Limits::of(Json5::LIMITS);

impl Render for Json5 {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Json5>(value)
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
