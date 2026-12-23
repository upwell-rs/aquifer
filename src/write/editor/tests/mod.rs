//! Applying edits with the format that writes a file, and what a refused edit may say.

mod dispatch;
mod errors;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod formats;

use serde::de::DeserializeOwned;

use super::*;
use crate::ConfigValue;
use crate::format::{Decode, Document, Edit, Format, FormatId, Value};
use crate::test_support::record;

/// Edits that set the dotted `path` to `value`.
fn set(path: &str, value: &ConfigValue) -> Edits {
    let mut edits = Edits::new();

    record(&mut edits, path, value);

    edits
}
