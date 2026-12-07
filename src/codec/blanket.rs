//! The blanket bridge (feature `serde-blanket`): every `Deserialize` type is a [`Codec`], read
//! through serde. It takes the place of the built-in impls of the types serde can read, which
//! are compiled out, so those types read through their `Deserialize` impls; the agreement
//! table holds the two readings to the same values and errors.

use serde::de::DeserializeOwned;

use super::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;

/// Reads `T` with [`ConfigReader::serde`]; an absent field reads as serde's derive reads a
/// missing one, so an `Option` is `None`.
impl<T: DeserializeOwned> Codec for T {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.serde()
    }

    fn absent<R: Resolve>(path: &str) -> Result<Self, TemplateError> {
        crate::de::absent(path)
    }
}
