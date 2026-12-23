//! TOML, behind the `toml` feature.

#[cfg(feature = "write")]
mod edit;

pub use aquifer_value::format::toml::Toml;

#[cfg(feature = "write")]
pub use self::edit::TomlDocument;
#[cfg(feature = "write")]
use super::render::limits::Limits;
use super::render::node::render_as;
#[cfg(feature = "write")]
use super::{Edit, Format};
use super::{Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;

/// What [`Toml`] can write, for its editor.
#[cfg(feature = "write")]
const LIMITS: Limits = Limits::of(Toml::LIMITS);

impl Render for Toml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Toml>(value)
    }
}

/// Edits the document in place with `toml_edit`, keeping its comments, key order, layout and
/// table styles.
#[cfg(feature = "write")]
impl Edit for Toml {
    type Document = TomlDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        TomlDocument::open(text)
    }
}
