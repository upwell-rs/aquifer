//! Format tests. The test formats below parse any text, and render any tree, to their own id,
//! so a test can tell which format of a set parsed or rendered a document. The parsing tests
//! live with the parsers, in `aquifer-value`.

#[cfg(feature = "write")]
mod edit;
mod render;

use super::{Format, FormatId, Render, RenderError};
use crate::{ConfigValue, ParseError};

macro_rules! test_format {
    ($name:ident, $id:literal, [$($extension:literal),*]) => {
        #[doc = concat!("The test format `", $id, "`.")]
        pub(super) struct $name;

        impl Format for $name {
            const ID: FormatId = FormatId::new($id);
            const EXTENSIONS: &'static [&'static str] = &[$($extension),*];

            fn parse(_text: &str) -> Result<ConfigValue, ParseError> {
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
#[cfg(feature = "write")]
test_format!(Epsilon, "epsilon", ["e"]);
#[cfg(feature = "write")]
test_format!(Zeta, "zeta", ["z"]);
