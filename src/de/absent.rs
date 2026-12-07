//! A field absent from the tree, read through serde the way serde's derive reads a missing
//! field: `None` for an `Option`, also inside a wrapper such as `Secret<Option<T>>`, and
//! [`TemplateErrorKind::Missing`] at the field's path for anything else, as the default
//! [`Codec::absent`](crate::Codec::absent) reports it.

use serde::de::{self, DeserializeOwned, Visitor};

use crate::codec::at_path;
use crate::error::{TemplateError, TemplateErrorKind};

/// Reads `T` for a field that is absent at `path`.
pub(crate) fn absent<T: DeserializeOwned>(path: &str) -> Result<T, TemplateError> {
    T::deserialize(Absent { path })
}

/// A `Deserializer` with no node behind it: an `Option` reads `None`, anything else is missing.
struct Absent<'a> {
    path: &'a str,
}

impl<'de> de::Deserializer<'de> for Absent<'_> {
    type Error = TemplateError;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
        Err(at_path(self.path, TemplateErrorKind::Missing))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_none()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}
