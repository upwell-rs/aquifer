//! Format tests. The test formats below parse any text, and render any tree, to their own id,
//! so a test can tell which format of a set parsed or rendered a document.

#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod builtin;
mod dispatch;
#[cfg(feature = "write")]
mod edit;
mod render;
#[cfg(any(
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod serde_formats;
mod set;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod syntax;
#[cfg(any(
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod tree;

use super::{Format, FormatId, FormatSet, Render, RenderError};
use crate::{ConfigValue, TemplateError};

macro_rules! test_format {
    ($name:ident, $id:literal, [$($extension:literal),*]) => {
        #[doc = concat!("The test format `", $id, "`.")]
        pub(super) struct $name;

        impl Format for $name {
            const ID: FormatId = FormatId::new($id);
            const EXTENSIONS: &'static [&'static str] = &[$($extension),*];

            fn parse(_text: &str) -> Result<ConfigValue, TemplateError> {
                ConfigValue::parsed_str($id)
            }
        }

        impl Render for $name {
            fn render(_value: &ConfigValue) -> Result<String, RenderError> {
                Ok($id.to_string())
            }
        }
    };
}

test_format!(Alpha, "alpha", ["a", "shared"]);
test_format!(Beta, "beta", ["b", "shared"]);
test_format!(Gamma, "gamma", ["c"]);
test_format!(Delta, "delta", ["d"]);
test_format!(Epsilon, "epsilon", ["e"]);
test_format!(Zeta, "zeta", ["z"]);

/// The id of the format of `S` that parses a `.{extension}` file, or `None` when no format
/// of `S` claims the extension.
fn claimant<S: FormatSet>(extension: &str) -> Option<String> {
    S::parse_by_extension(extension, "").map(parsed_id)
}

/// The id of the set's first format, which parses an in-memory document.
fn first<S: FormatSet>() -> Option<String> {
    S::parse_first("").map(parsed_id)
}

fn parsed_id(parsed: Result<ConfigValue, TemplateError>) -> String {
    match parsed.expect("a test format parses any text") {
        ConfigValue::Str(id) => id.as_literal().expect("a literal id").to_string(),
        other => panic!("a test format parses to its id, not {other:?}"),
    }
}
