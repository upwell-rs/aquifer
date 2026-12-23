//! JSON5, behind the `json5` feature.

pub use aquifer_value::format::json5::Json5;

use super::render::writer::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;

impl Render for Json5 {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Json5>(value)
    }
}
