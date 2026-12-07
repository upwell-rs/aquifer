//! TOML, behind the `toml` feature.

mod reason;

use toml::Value as TomlValue;

use super::{Format, FormatId, Location, SyntaxError};
use crate::{ConfigStr, ConfigValue, ParseError, ParseErrorKind};

/// TOML (`.toml`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Toml;

impl Format for Toml {
    const ID: FormatId = FormatId::new("toml");
    const EXTENSIONS: &'static [&'static str] = &["toml"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        let value: TomlValue = toml::from_str(text)
            .map_err(|error| ParseErrorKind::Syntax(syntax_error(text, &error)))?;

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
/// placeholders in every string leaf, whose errors name the leaf's key. Datetimes are rendered to their TOML string
/// form (a literal leaf), so they round-trip into `String` targets.
fn from_toml(value: TomlValue) -> Result<ConfigValue, ParseError> {
    let normalized = match value {
        TomlValue::String(s) => ConfigValue::Str(ConfigStr::parse(&s)?),
        TomlValue::Integer(n) => ConfigValue::Int(i128::from(n)),
        TomlValue::Float(f) => ConfigValue::Float(f),
        TomlValue::Boolean(b) => ConfigValue::Bool(b),
        TomlValue::Datetime(dt) => ConfigValue::Str(ConfigStr::parse(&dt.to_string())?),

        TomlValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());

            for (index, item) in items.into_iter().enumerate() {
                out.push(from_toml(item).map_err(|error| error.under_index(index))?);
            }

            ConfigValue::Array(out)
        }

        TomlValue::Table(table) => {
            let mut out = Vec::with_capacity(table.len());

            for (key, item) in table {
                let item = from_toml(item).map_err(|error| error.under_key(&key))?;

                out.push((key, item));
            }

            ConfigValue::Table(out)
        }
    };

    Ok(normalized)
}
