//! `ConfigManager` loading tests. The ones that need a parser read TOML and live in [`toml`];
//! the rest run in every feature combination.

use super::ConfigManager;
use crate::format::Nil;
use crate::managed::ConfigErrorKind;
use crate::sources::Origin;
use crate::sources::tests::{Lines, table};

#[cfg(feature = "toml")]
mod provider;
#[cfg(feature = "toml")]
mod toml;

#[test]
fn from_str_with_an_empty_format_set_is_an_unsupported_format() {
    let result = ConfigManager::<Nil>::from_str("port = 1");

    assert!(
        matches!(result, Err(ref error) if matches!(error.kind(), ConfigErrorKind::UnsupportedFormat { path } if path.as_os_str() == "<in-memory>"))
    );
}

#[test]
fn from_str_is_one_in_memory_layer_that_is_not_watched() {
    let manager = ConfigManager::<Lines>::from_str("port = 1\n").expect("the document parses");

    assert_eq!(manager.root(), &table(&[("port", "1")]));
    assert_eq!(manager.sources(), [Origin::Memory("<in-memory>".into())]);
    assert!(
        manager.watch_hints().is_empty(),
        "a document is not watched"
    );
}
