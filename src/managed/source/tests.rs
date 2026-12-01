//! `ConfigManager` loading tests. The ones that need a parser read TOML and live in [`toml`];
//! the rest run in every feature combination.

use super::ConfigManager;
use crate::format::Nil;
use crate::managed::ConfigError;

#[cfg(feature = "toml")]
mod provider;
#[cfg(feature = "toml")]
mod toml;

#[test]
fn from_str_with_an_empty_format_set_is_an_unsupported_format() {
    let result = ConfigManager::<Nil>::from_str("port = 1");

    assert!(
        matches!(result, Err(ConfigError::UnsupportedFormat { path }) if path.as_os_str() == "<in-memory>")
    );
}
