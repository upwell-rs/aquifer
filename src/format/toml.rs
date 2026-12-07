//! TOML, behind the `toml` feature.

#[cfg(feature = "write")]
mod edit;

pub use aquifer_value::format::toml::Toml;

#[cfg(feature = "write")]
pub use self::edit::TomlDocument;
#[cfg(feature = "write")]
use super::Edit;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::{Format, Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;

/// TOML has no null, reads integers as `i64`, writes `inf` and `nan`, and is a table at its
/// root.
const LIMITS: Limits = Limits {
    null: false,
    ints: Ints::I64,
    non_finite: true,
    integral_floats: true,
    root_table: true,
};

impl Render for Toml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, toml::to_string)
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
