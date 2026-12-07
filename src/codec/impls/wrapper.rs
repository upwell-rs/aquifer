//! Types that read as the value they wrap, and the raw subtree itself.

use crate::codec::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;
use crate::secret::Secret;
use crate::value::ConfigValue;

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

impl<T: Codec> Codec for Box<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        T::decode(reader).map(Box::new)
    }
}

/// Reads exactly like `T`.
impl<T: Codec> Codec for Secret<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        T::decode(reader).map(Secret::new)
    }
}

/// The raw subtree, cloned as it stands: nothing in it is resolved.
impl Codec for ConfigValue {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(reader.node.clone())
    }
}
