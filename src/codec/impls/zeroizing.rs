//! `Zeroizing<T>` (feature `zeroize`), which reads exactly like the value it wipes on drop.

use zeroize::{Zeroize, Zeroizing};

use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;

/// Reads exactly like `T`, an absent field included, so `Secret<Zeroizing<String>>` binds
/// anywhere a `Secret<String>` does.
impl<T: Codec + Zeroize> Codec for Zeroizing<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        T::decode(reader).map(Zeroizing::new)
    }

    fn absent<R: Resolve>(path: &str) -> Result<Self, TemplateError> {
        T::absent::<R>(path).map(Zeroizing::new)
    }
}

#[cfg(test)]
mod tests;
