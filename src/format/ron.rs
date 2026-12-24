//! RON (Rusty Object Notation), behind the `ron` feature.

pub use aquifer_value::format::ron::Ron;
#[cfg(feature = "write")]
pub use upwell_format::edit::RonDocument;

use super::render::writer::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;
use upwell_format::Pretty;

impl Render for Ron {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<Ron>>(value)
    }
}
