//! `ConfigManager` loading tests. The ones that need a parser read TOML and live in [`toml`];
//! the rest run in every feature combination.

use super::{ConfigManager, Format, FormatId, Parser};
use crate::managed::ConfigError;

#[cfg(feature = "toml")]
mod provider;
#[cfg(feature = "toml")]
mod toml;

/// A format with no parser, as `Dynamic` is when no format feature is enabled.
struct NoFormat;

impl Format for NoFormat {
    const ID: FormatId = FormatId::Dynamic;

    fn parsers() -> Vec<(&'static str, Parser)> {
        Vec::new()
    }
}

#[test]
fn from_str_without_a_parser_is_an_unsupported_format() {
    let result = ConfigManager::<NoFormat>::from_str("port = 1");

    assert!(
        matches!(result, Err(ConfigError::UnsupportedFormat { path }) if path.as_os_str() == "<in-memory>")
    );
}
