//! JSON parsed with SIMD by `sonic-rs`, behind the `sonic-rs` feature.

use super::tree::Raw;
use super::{Format, FormatId, SyntaxError};
use crate::{ConfigValue, ParseError, ParseErrorKind};

/// JSON (`.json`), parsed with `sonic-rs`. It claims `.json` like `Json` and precedes it in
/// aquifer's `Enabled` set, so with both features on, `.json` files parse with `sonic-rs`.
/// Name `Json` in a set ahead of it to prefer `serde_json`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SonicJson;

impl Format for SonicJson {
    const ID: FormatId = FormatId::new("sonic-json");
    const EXTENSIONS: &'static [&'static str] = &["json"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        let raw: Raw = sonic_rs::from_str(text).map_err(|error| {
            ParseErrorKind::Syntax(SyntaxError::at(Self::ID, error.line(), error.column()))
        })?;

        raw.into_value()
    }
}
