//! YAML, behind the `yaml` feature.

pub use aquifer_value::format::yaml::Yaml;
#[cfg(feature = "write")]
pub use upwell_format::edit::YamlDocument;

use super::render::writer::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;
use upwell_format::Pretty;

impl Render for Yaml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<Yaml>>(value)
    }
}
