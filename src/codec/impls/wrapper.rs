//! Types that read as the value they wrap.

use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;
use crate::secret::Secret;

/// `null` reads as `None`, as does an absent field; any other node as `Some(T)`.
impl<T: Codec> Codec for Option<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        if reader.is_null() {
            return Ok(None);
        }

        T::decode(reader).map(Some)
    }

    fn absent<R: Resolve>(_path: &str) -> Result<Self, TemplateError> {
        Ok(None)
    }
}

/// Reads exactly like `T`, an absent field included.
impl<T: Codec> Codec for Box<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        T::decode(reader).map(Box::new)
    }

    fn absent<R: Resolve>(path: &str) -> Result<Self, TemplateError> {
        T::absent::<R>(path).map(Box::new)
    }
}

/// Reads exactly like `T`, an absent field included, so an absent `Secret<Option<T>>` is a
/// secret `None`, as serde reads it.
impl<T: Codec> Codec for Secret<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        T::decode(reader).map(Secret::new)
    }

    fn absent<R: Resolve>(path: &str) -> Result<Self, TemplateError> {
        T::absent::<R>(path).map(Secret::new)
    }
}
