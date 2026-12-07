//! RON (Rusty Object Notation), behind the `ron` feature.

use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::tree::Raw;
#[cfg(feature = "write")]
use super::{Edit, Rewrite};
use super::{Format, FormatId, Render, RenderError, SyntaxError};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::ConfigValue;

/// RON (`.ron`). A struct reads as a table of its fields; non-string map keys are written
/// in their natural text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ron;

impl Format for Ron {
    const ID: FormatId = FormatId::new("ron");
    const EXTENSIONS: &'static [&'static str] = &["ron"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let raw: Raw = ron::from_str(text).map_err(|error| {
            let at = error.span.start;

            TemplateErrorKind::Syntax(SyntaxError::at(Self::ID, at.line, at.col))
        })?;

        raw.into_value()
    }
}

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

/// Rewrites the whole document with its [`Render`] impl.
#[cfg(feature = "write")]
impl Edit for Ron {
    type Document = Rewrite<Self>;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        Rewrite::open(text)
    }
}
