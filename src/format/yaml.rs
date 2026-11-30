//! YAML, behind the `yaml` feature.

use serde_yaml_ng::Value as YamlValue;

use super::{AnyFormat, Format, FormatId, FormatSet};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::{ConfigStr, ConfigValue};

/// YAML (`.yaml`, `.yml`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Yaml;

impl Format for Yaml {
    const ID: FormatId = FormatId::new("yaml");
    const EXTENSIONS: &'static [&'static str] = &["yaml", "yml"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let value: YamlValue =
            serde_yaml_ng::from_str(text).map_err(|e| TemplateErrorKind::Syntax(Box::new(e)))?;

        from_yaml(value)
    }
}

/// `Yaml` alone as a set, so `ConfigManager::<Yaml>` compiles until the manager loses its
/// format parameter.
impl FormatSet for Yaml {
    const LEN: usize = 1;

    fn format(index: usize) -> AnyFormat {
        <(Self,)>::format(index)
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

    Err(TemplateErrorKind::Message(format!("unrepresentable YAML number: {n}")).into())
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
