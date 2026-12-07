//! RON (Rusty Object Notation), behind the `ron` feature.

#[cfg(feature = "write")]
mod edit;

pub use aquifer_value::format::ron::Ron;

#[cfg(feature = "write")]
use super::Edit;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::{Format, Render, RenderError};
use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::error::TemplateError;

#[cfg(feature = "write")]
pub use edit::RonDocument;

/// RON reads integers as `i64` or `u64`, and writes `None`, `inf` and `NaN`.
const LIMITS: Limits = Limits {
    null: true,
    ints: Ints::I64OrU64,
    non_finite: true,
    integral_floats: true,
    root_table: false,
};

impl Render for Ron {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, |node| {
            ron::ser::to_string_pretty(node, ron::ser::PrettyConfig::default())
        })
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
