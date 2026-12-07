//! YAML, behind the `yaml` feature.

#[cfg(feature = "write")]
mod edit;

pub use aquifer_value::format::yaml::Yaml;

#[cfg(feature = "write")]
pub use self::edit::YamlDocument;

#[cfg(feature = "write")]
use super::Edit;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::{Format, Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;

/// YAML reads integers as `i64` or `u64`, and writes null, `.inf` and `.nan`.
const LIMITS: Limits = Limits {
    null: true,
    ints: Ints::I64OrU64,
    non_finite: true,
    integral_floats: true,
    root_table: false,
};

impl Render for Yaml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, serde_yaml_ng::to_string)
    }
}

/// Edits the document in place with `yaml-edit`, keeping its comments, key order, layout and
/// mapping styles.
#[cfg(feature = "write")]
impl Edit for Yaml {
    type Document = YamlDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        YamlDocument::open(text)
    }
}
