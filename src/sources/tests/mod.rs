//! Source and engine tests. `Lines` is a tiny format (`key=value` per line) so the tests read
//! real text without depending on the `toml` or `yaml` features.

mod compose;
mod engine;
mod source;
#[cfg(feature = "write")]
mod write;

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::de::value::{Error as ValueError, MapDeserializer};

use crate::ConfigValue;
use crate::format::{Decode, Format, FormatError, FormatId};

/// `key=value` lines into a flat table of strings; a line without `=` fails to parse.
pub(crate) struct Lines;

impl Format for Lines {
    const ID: FormatId = FormatId::new("lines");
    const EXTENSIONS: &'static [&'static str] = &["lines"];
}

impl<T: DeserializeOwned> Decode<T> for Lines {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        decode_lines(Self::ID, '=', "a line without '='", bytes)
    }
}

/// `key{separator}value` lines as a flat table of strings, for the test formats. A line without
/// `separator` is a syntax error of `format`, for `reason`.
fn decode_lines<T: DeserializeOwned>(
    format: FormatId,
    separator: char,
    reason: &'static str,
    bytes: &[u8],
) -> Result<T, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::syntax(format))?;
    let entries = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split_once(separator)
                .map(|(key, value)| (key.trim(), value.trim()))
                .ok_or_else(|| FormatError::syntax(format).with_reason(reason))
        })
        .collect::<Result<Vec<_>, _>>()?;

    T::deserialize(MapDeserializer::<_, ValueError>::new(entries.into_iter()))
        .map_err(|_| FormatError::data(format))
}

/// `key:value` lines, claiming `.pairs` and also `.lines` after [`Lines`] in a set, so a test
/// can tell which format of a set parsed a file.
pub(crate) struct Pairs;

impl Format for Pairs {
    const ID: FormatId = FormatId::new("pairs");
    const EXTENSIONS: &'static [&'static str] = &["pairs", "lines"];
}

impl<T: DeserializeOwned> Decode<T> for Pairs {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        decode_lines(Self::ID, ':', "a line without ':'", bytes)
    }
}

/// `Lines` and `Pairs` write back, so a reloader over them has the write API.
#[cfg(feature = "write")]
mod editing {
    use super::{Lines, Pairs};
    use crate::ConfigValue;
    use crate::TemplateError;
    use crate::format::{Edit, Format, Render, RenderError, RenderErrorKind, Rewrite};

    /// A flat table of strings as `key{separator}value` lines.
    fn render<F: Format>(value: &ConfigValue, separator: &str) -> Result<String, RenderError> {
        let unsupported = |path: &str| {
            RenderError::new(
                F::ID,
                path,
                RenderErrorKind::Unsupported("a flat table of strings"),
            )
        };
        let ConfigValue::Table(entries) = value else {
            return Err(unsupported(""));
        };
        let mut text = String::new();

        for (key, item) in entries {
            let ConfigValue::Str(item) = item else {
                return Err(unsupported(key));
            };

            text.push_str(&format!("{key}{separator}{}\n", item.to_source()));
        }

        Ok(text)
    }

    impl Render for Lines {
        fn render(value: &ConfigValue) -> Result<String, RenderError> {
            render::<Self>(value, "=")
        }
    }

    impl Edit for Lines {
        type Document = Rewrite<Self>;

        fn open(text: &str) -> Result<Self::Document, TemplateError> {
            Rewrite::open(text)
        }
    }

    impl Render for Pairs {
        fn render(value: &ConfigValue) -> Result<String, RenderError> {
            render::<Self>(value, ":")
        }
    }

    impl Edit for Pairs {
        type Document = Rewrite<Self>;

        fn open(text: &str) -> Result<Self::Document, TemplateError> {
            Rewrite::open(text)
        }
    }
}

/// A flat table of string leaves, as `Lines` parses it.
pub(crate) fn table(entries: &[(&str, &str)]) -> ConfigValue {
    ConfigValue::Table(
        entries
            .iter()
            .map(|(key, value)| {
                let leaf = ConfigValue::parsed_str(value).expect("a plain string parses");

                ((*key).to_string(), leaf)
            })
            .collect(),
    )
}

/// Writes `text` to `dir/name` and returns the path.
pub(crate) fn write(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
    let path = dir.join(name);

    std::fs::write(&path, text).expect("write the test file");

    path
}
