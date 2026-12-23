//! JSON parsed with SIMD by `sonic-rs`, behind the `sonic-rs` feature.

pub use aquifer_value::format::sonic::SonicJson;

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
use upwell_format::Pretty;

/// What [`SonicJson`] can write, for its editor.
#[cfg(feature = "write")]
const LIMITS: Limits = Limits::of(SonicJson::LIMITS);

impl Render for SonicJson {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<SonicJson>>(value)
    }
}

/// The syntax the editor reads and writes: strict JSON.
#[cfg(feature = "write")]
static DIALECT: Dialect = Dialect {
    format: SonicJson::ID,
    limits: &LIMITS,
    json5: false,
};

/// Edits the document in place with `jsonc-parser`, as strict JSON, keeping its comments, key order
/// and layout.
#[cfg(feature = "write")]
impl Edit for SonicJson {
    type Document = JsonDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        JsonDocument::open(text, &DIALECT)
    }
}
