//! Source and engine tests. `Lines` is a tiny format (`key=value` per line) so the tests read
//! real text without depending on the `toml` or `yaml` features.

mod compose;
mod engine;
mod source;
#[cfg(feature = "write")]
mod write;

use std::path::Path;

use crate::format::{Format, FormatId};
use crate::{ConfigValue, TemplateError};

/// `key=value` lines into a flat table of strings; a line without `=` fails to parse.
pub(crate) struct Lines;

impl Format for Lines {
    const ID: FormatId = FormatId::new("lines");
    const EXTENSIONS: &'static [&'static str] = &["lines"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let mut entries = Vec::new();

        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let Some((key, value)) = line.split_once('=') else {
                return Err(serde::de::Error::custom("a line without '='"));
            };

            entries.push((
                key.trim().to_string(),
                ConfigValue::parsed_str(value.trim())?,
            ));
        }

        Ok(ConfigValue::Table(entries))
    }
}

/// `key:value` lines, claiming `.pairs` and also `.lines` after [`Lines`] in a set, so a test
/// can tell which format of a set parsed a file.
pub(crate) struct Pairs;

impl Format for Pairs {
    const ID: FormatId = FormatId::new("pairs");
    const EXTENSIONS: &'static [&'static str] = &["pairs", "lines"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let mut entries = Vec::new();

        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let Some((key, value)) = line.split_once(':') else {
                return Err(serde::de::Error::custom("a line without ':'"));
            };

            entries.push((
                key.trim().to_string(),
                ConfigValue::parsed_str(value.trim())?,
            ));
        }

        Ok(ConfigValue::Table(entries))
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
