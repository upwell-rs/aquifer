//! Format tests. The test formats below parse any text, and render any tree, to their own id,
//! so a test can tell which format of a set parsed or rendered a document. The parsing tests
//! live with the set functions, in `aquifer-value`.

#[cfg(feature = "write")]
mod edit;
mod render;

use serde::de::DeserializeOwned;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};

use super::{Decode, Format, FormatError, FormatId, Render, RenderError};
use crate::ConfigValue;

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

                T::deserialize(id).map_err(|_| FormatError::data(Self::ID))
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
