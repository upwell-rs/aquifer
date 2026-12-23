//! TOML, behind the `toml` feature.

pub use aquifer_value::format::toml::Toml;
#[cfg(feature = "write")]
pub use upwell_format::edit::TomlDocument;

use super::render::writer::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;

impl Render for Toml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Toml>(value)
    }
}
