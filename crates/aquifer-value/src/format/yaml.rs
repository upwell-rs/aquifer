//! YAML, behind the `yaml` feature.

use serde_yaml_ng::Value as YamlValue;

use super::{Format, FormatId, SyntaxError};
use crate::{ConfigStr, ConfigValue, ParseError, ParseErrorKind};

/// YAML (`.yaml`, `.yml`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Yaml;

impl Format for Yaml {
    const ID: FormatId = FormatId::new("yaml");
    const EXTENSIONS: &'static [&'static str] = &["yaml", "yml"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        let value: YamlValue = serde_yaml_ng::from_str(text).map_err(|error| {
            let syntax = match error.location() {
                Some(at) => SyntaxError::at(Self::ID, at.line(), at.column()),
                None => SyntaxError::new(Self::ID),
            };

            ParseErrorKind::Syntax(syntax)
        })?;

        from_yaml(value)
    }
}

/// Normalizes a parsed YAML value into the shared [`ConfigValue`] tree, parsing
/// placeholders in every string leaf, whose errors name the leaf's key. Non-string mapping keys are stringified;
/// tagged values are unwrapped to their inner value.
fn from_yaml(value: YamlValue) -> Result<ConfigValue, ParseError> {
    let normalized = match value {
        YamlValue::Null => ConfigValue::Null,
        YamlValue::Bool(b) => ConfigValue::Bool(b),
        YamlValue::String(s) => ConfigValue::Str(ConfigStr::parse(&s)?),
        YamlValue::Number(n) => number_to_value(n)?,

        YamlValue::Sequence(items) => {
            let mut out = Vec::with_capacity(items.len());

            for (index, item) in items.into_iter().enumerate() {
                out.push(from_yaml(item).map_err(|error| error.under_index(index))?);
            }

            ConfigValue::Array(out)
        }

        YamlValue::Mapping(mapping) => {
            let mut out = Vec::with_capacity(mapping.len());

            for (key, item) in mapping {
                let key = stringify_key(key);
                let item = from_yaml(item).map_err(|error| error.under_key(&key))?;

                out.push((key, item));
            }

            ConfigValue::Table(out)
        }

        YamlValue::Tagged(tagged) => from_yaml(tagged.value)?,
    };

    Ok(normalized)
}

/// Converts a YAML number to an integer or float `ConfigValue`, widening integers to
/// `i128`.
fn number_to_value(n: serde_yaml_ng::Number) -> Result<ConfigValue, ParseError> {
    if let Some(i) = n.as_i64() {
        return Ok(ConfigValue::Int(i128::from(i)));
    }

    if let Some(u) = n.as_u64() {
        return Ok(ConfigValue::Int(i128::from(u)));
    }

    if let Some(f) = n.as_f64() {
        return Ok(ConfigValue::Float(f));
    }

    Err(ParseErrorKind::Message("a YAML number cannot be represented".to_string()).into())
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
