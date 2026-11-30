//! Format tests. The test formats below parse any text to their own id, so a test can tell
//! which format parsed a document.

mod any;
#[cfg(any(feature = "toml", feature = "yaml"))]
mod builtin;
mod formats;
mod set;

use super::{Format, FormatId, FormatSet};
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
    };
}

test_format!(Alpha, "alpha", ["a", "shared"]);
test_format!(Beta, "beta", ["b", "shared"]);
test_format!(Gamma, "gamma", ["c"]);
test_format!(Delta, "delta", ["d"]);
test_format!(Epsilon, "epsilon", ["e"]);
test_format!(Zeta, "zeta", ["z"]);
test_format!(AlphaAgain, "alpha", ["again"]);

/// The ids of `S`, in set order.
fn ids<S: FormatSet>() -> Vec<&'static str> {
    (0..S::LEN)
        .map(|index| S::format(index).id().as_str())
        .collect()
}
