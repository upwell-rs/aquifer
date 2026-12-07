//! YAML, behind the `yaml` feature.

#[cfg(feature = "write")]
mod edit;

use serde_yaml_ng::Value as YamlValue;

#[cfg(feature = "write")]
pub use self::edit::YamlDocument;

#[cfg(feature = "write")]
use super::Edit;
use super::render::limits::{Ints, Limits};
use super::render::node::render_with;
use super::{Format, FormatId, Render, RenderError, SyntaxError};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::{ConfigStr, ConfigValue};

/// YAML (`.yaml`, `.yml`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Yaml;

impl Format for Yaml {
    const ID: FormatId = FormatId::new("yaml");
    const EXTENSIONS: &'static [&'static str] = &["yaml", "yml"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let value: YamlValue = serde_yaml_ng::from_str(text).map_err(|error| {
            let syntax = match error.location() {
                Some(at) => SyntaxError::at(Self::ID, at.line(), at.column()),
                None => SyntaxError::new(Self::ID),
            };

            TemplateErrorKind::Syntax(syntax)
        })?;

        from_yaml(value)
    }
}

/// Normalizes a parsed YAML value into the shared [`ConfigValue`] tree, parsing
/// placeholders in every string leaf. Non-string mapping keys are stringified;
/// tagged values are unwrapped to their inner value.
fn from_yaml(value: YamlValue) -> Result<ConfigValue, TemplateError> {
    let normalized = match value {
        YamlValue::Null => ConfigValue::Null,
        YamlValue::Bool(b) => ConfigValue::Bool(b),
        YamlValue::String(s) => ConfigValue::Str(ConfigStr::parse(&s)?),
        YamlValue::Number(n) => number_to_value(n)?,

        YamlValue::Sequence(items) => {
            let mut out = Vec::with_capacity(items.len());

            for item in items {
                out.push(from_yaml(item)?);
            }

            ConfigValue::Array(out)
        }

        YamlValue::Mapping(mapping) => {
            let mut out = Vec::with_capacity(mapping.len());

            for (key, item) in mapping {
                out.push((stringify_key(key), from_yaml(item)?));
            }

            ConfigValue::Table(out)
        }

        YamlValue::Tagged(tagged) => from_yaml(tagged.value)?,
    };

    Ok(normalized)
}

/// Converts a YAML number to an integer or float `ConfigValue`, widening integers to
/// `i128`.
fn number_to_value(n: serde_yaml_ng::Number) -> Result<ConfigValue, TemplateError> {
    if let Some(i) = n.as_i64() {
        return Ok(ConfigValue::Int(i128::from(i)));
    }

    if let Some(u) = n.as_u64() {
        return Ok(ConfigValue::Int(i128::from(u)));
    }

    if let Some(f) = n.as_f64() {
        return Ok(ConfigValue::Float(f));
    }

    Err(TemplateErrorKind::Message("a YAML number cannot be represented".to_string()).into())
}

/// Renders a mapping key to its string form. Scalar keys use their natural text;
/// anything else falls back to YAML's debug rendering.
fn stringify_key(key: YamlValue) -> String {
    match key {
        YamlValue::String(s) => s,
        YamlValue::Bool(b) => b.to_string(),
        YamlValue::Number(n) => n.to_string(),
        other => format!("{other:?}"),
    }
}

/// YAML reads integers as `i64` or `u64`, and writes null, `.inf` and `.nan`.
const LIMITS: Limits = Limits {
    null: true,
    ints: Ints::I64OrU64,
    non_finite: true,
    integral_floats: true,
    root_table: false,
};

impl Render for Yaml {
    fn render(value: &ConfigValue) -> Result<String, RenderError> {
        render_with(Self::ID, &LIMITS, value, serde_yaml_ng::to_string)
    }
}

/// Edits the document in place with `yaml-edit`, keeping its comments, key order, layout and
/// mapping styles.
#[cfg(feature = "write")]
impl Edit for Yaml {
    type Document = YamlDocument;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        YamlDocument::open(text)
    }
}
