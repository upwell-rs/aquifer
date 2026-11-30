//! JSON parsed with SIMD by `sonic-rs`, behind the `sonic-rs` feature.

use super::tree::Raw;
use super::{Format, FormatId};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::value::ConfigValue;

/// JSON (`.json`), parsed with `sonic-rs`. It claims `.json` like `Json` and
/// precedes it in [`Enabled`](super::Enabled), so with both features on, `.json` files parse
/// with `sonic-rs`. Name `Json` in a set ahead of it to prefer `serde_json`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SonicJson;

impl Format for SonicJson {
    const ID: FormatId = FormatId::new("sonic-json");
    const EXTENSIONS: &'static [&'static str] = &["json"];

    fn parse(text: &str) -> Result<ConfigValue, TemplateError> {
        let raw: Raw =
            sonic_rs::from_str(text).map_err(|e| TemplateErrorKind::Syntax(Box::new(e)))?;

        raw.into_value()
    }
}
