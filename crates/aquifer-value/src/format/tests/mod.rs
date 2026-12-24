//! Format tests. The test formats below parse any text to their own id, so a test can tell
//! which format of a set parsed a document.

#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod builtin;
mod custom;
mod dispatch;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod keyed;
mod rejection;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod repeated;
#[cfg(any(
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod serde_formats;
mod set;
#[cfg(any(feature = "toml", feature = "yaml", feature = "ron"))]
mod shapes;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod syntax;
mod tree;

use serde::de::DeserializeOwned;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};

use super::{
    ConfigFormats, Decode, Format, FormatError, FormatId, parse, parse_by_extension, parse_first,
};
use crate::{ConfigValue, ParseError, ParseErrorKind};

macro_rules! test_format {
    ($name:ident, $id:literal, [$($extension:literal),*]) => {
        #[doc = concat!("The test format `", $id, "`.")]
        pub(super) struct $name;

        impl Format for $name {
            const ID: FormatId = FormatId::new($id);
            const EXTENSIONS: &'static [&'static str] = &[$($extension),*];
        }

        impl<T: DeserializeOwned> Decode<T> for $name {
            fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
                let id: StrDeserializer<'_, ValueError> = $id.into_deserializer();

                T::deserialize(id).map_err(|error| FormatError::data(Self::ID).with_source(error))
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
fn claimant<S: ConfigFormats>(extension: &str) -> Option<String> {
    parse_by_extension::<S>(extension, "").map(parsed_id)
}

/// The id of the set's first format, which parses an in-memory document.
fn first<S: ConfigFormats>() -> Option<String> {
    parse_first::<S>("").map(parsed_id)
}

fn parsed_id(parsed: Result<ConfigValue, ParseError>) -> String {
    match parsed.expect("a test format parses any text") {
        ConfigValue::Str(id) => id.as_literal().expect("a literal id").to_string(),
        other => panic!("a test format parses to its id, not {other:?}"),
    }
}

/// The string leaf `raw` parses into.
fn string(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

/// The syntax error `error` holds; fails when it is any other error.
fn syntax_error(error: &ParseError) -> &FormatError {
    match error.kind() {
        ParseErrorKind::Syntax(syntax) => syntax,
        other => panic!("expected a syntax error, got {other:?}"),
    }
}

/// The reason `F` gives for rejecting `document`.
fn reason_of<F: Format + ConfigFormats>(document: &str) -> Option<&'static str> {
    let error = parse::<F>(document).expect_err("the document does not parse");

    syntax_error(&error).reason()
}

/// The tree of `document`, which `F` reads.
#[cfg(any(feature = "toml", feature = "yaml"))]
fn reads<F: Format + ConfigFormats>(document: &str) -> ConfigValue {
    parse::<F>(document).expect("the document parses")
}
