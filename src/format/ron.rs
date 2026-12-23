//! RON (Rusty Object Notation), behind the `ron` feature.

#[cfg(feature = "write")]
mod edit;

pub use aquifer_value::format::ron::Ron;

#[cfg(feature = "write")]
use super::Edit;
use super::render::node::render_as;
use super::{Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;
use upwell_format::Pretty;

#[cfg(feature = "write")]
pub use edit::RonDocument;

impl Render for Ron {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_as::<Pretty<Ron>>(value)
    }
}

/// Edits a document in place with [`RonDocument`], keeping its comments, order and layout.
#[cfg(feature = "write")]
impl Edit for Ron {
    type Document = RonDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        RonDocument::open(text)
    }
}
