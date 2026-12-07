//! TOML, behind the `toml` feature.

#[cfg(feature = "write")]
mod edit;
mod reason;

use toml::Value as TomlValue;

#[cfg(feature = "write")]
pub use self::edit::TomlDocument;
#[cfg(feature = "write")]
use super::Edit;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::{Format, FormatId, Location, Render, RenderError, SyntaxError};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::{ConfigStr, ConfigValue};

/// TOML (`.toml`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Toml;

impl Format for Toml {
    const ID: FormatId = FormatId::new("toml");
    const EXTENSIONS: &'static [&'static str] = &["toml"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let value: TomlValue = toml::from_str(text)
            .map_err(|error| TemplateErrorKind::Syntax(syntax_error(text, &error)))?;

        from_toml(value)
    }
}

/// `error` as a [`SyntaxError`] keeping its location and, when it is a known one, its
/// description, and dropping its message, which quotes the offending line.
fn syntax_error(text: &str, error: &toml::de::Error) -> SyntaxError {
    let mut syntax = SyntaxError::new(Toml::ID);

    if let Some(span) = error.span() {
        syntax = syntax.with_location(Location::of_offset(text, span.start));
    }

    if let Some(reason) = reason::known(error.message()) {
        syntax = syntax.with_reason(reason);
    }

    syntax
}

/// Normalizes a parsed TOML value into the shared [`ConfigValue`] tree, parsing
/// placeholders in every string leaf. Datetimes are rendered to their TOML string
/// form (a literal leaf), so they round-trip into `String` targets.
fn from_toml(value: TomlValue) -> Result<ConfigValue, TemplateError> {
    let normalized = match value {
        TomlValue::String(s) => ConfigValue::Str(ConfigStr::parse(&s)?),
        TomlValue::Integer(n) => ConfigValue::Int(i128::from(n)),
        TomlValue::Float(f) => ConfigValue::Float(f),
        TomlValue::Boolean(b) => ConfigValue::Bool(b),
        TomlValue::Datetime(dt) => ConfigValue::Str(ConfigStr::parse(&dt.to_string())?),

        TomlValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());

            for item in items {
                out.push(from_toml(item)?);
            }

            ConfigValue::Array(out)
        }

        TomlValue::Table(table) => {
            let mut out = Vec::with_capacity(table.len());

            for (key, item) in table {
                out.push((key, from_toml(item)?));
            }

            ConfigValue::Table(out)
        }
    };

    Ok(normalized)
}

/// TOML has no null, reads integers as `i64`, writes `inf` and `nan`, and is a table at its
/// root.
const LIMITS: Limits = Limits {
    null: false,
    ints: Ints::I64,
    non_finite: true,
    integral_floats: true,
    root_table: true,
};

impl Render for Toml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, toml::to_string)
    }
}

/// Edits the document in place with `toml_edit`, keeping its comments, key order, layout and
/// table styles.
#[cfg(feature = "write")]
impl Edit for Toml {
    type Document = TomlDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        TomlDocument::open(text)
    }
}
