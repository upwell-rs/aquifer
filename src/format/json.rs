//! JSON, behind the `json` feature.

pub use aquifer_value::format::json::Json;

use super::render::writer::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;
use upwell_format::Pretty;

impl Render for Json {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<Json>>(value)
    }
}
