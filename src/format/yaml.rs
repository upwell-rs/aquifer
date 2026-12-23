//! YAML, behind the `yaml` feature.

#[cfg(feature = "write")]
mod edit;

pub use aquifer_value::format::yaml::Yaml;

#[cfg(feature = "write")]
pub use self::edit::YamlDocument;

#[cfg(feature = "write")]
use super::render::limits::Limits;
use super::render::node::render_as;
#[cfg(feature = "write")]
use super::{Edit, Format};
use super::{Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;
use upwell_format::Pretty;

/// What [`Yaml`] can write, for its editor.
#[cfg(feature = "write")]
const LIMITS: Limits = Limits::of(Yaml::LIMITS);

impl Render for Yaml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<Yaml>>(value)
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
