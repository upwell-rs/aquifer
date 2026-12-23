//! JSON parsed with SIMD by `sonic-rs`, behind the `sonic-rs` feature.

pub use aquifer_value::format::sonic::SonicJson;

use super::render::writer::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;
use upwell_format::Pretty;

impl Render for SonicJson {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<SonicJson>>(value)
    }
}
