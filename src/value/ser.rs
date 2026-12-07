//! A serde [`Serializer`] into the shared tree, for writing a typed value back to a file.

use std::fmt;

use serde::ser::{self, Serialize, Serializer};

use super::{ConfigStr, ConfigValue};

/// Serializes `value` into a tree. Every string becomes a [`ConfigStr::literal`], so a `$` in
/// it is written escaped and never becomes a placeholder. An enum is written as serde's
/// default, externally tagged representation, and `None` and `()` as null.
pub(crate) fn to_value<T: Serialize + ?Sized>(value: &T) -> Result<ConfigValue, ToValueError> {
    value.serialize(ValueSerializer)
}

/// A value that cannot be serialized into a tree. It keeps no message, since a serializer's
/// message may quote the value.
#[derive(Debug)]
pub(crate) struct ToValueError;

impl fmt::Display for ToValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the value cannot be serialized into a config tree")
    }
}

impl std::error::Error for ToValueError {}

impl ser::Error for ToValueError {
    fn custom<T: fmt::Display>(_message: T) -> Self {
        Self
    }
}

/// The serializer [`to_value`] runs.
struct ValueSerializer;

/// The items of a sequence or tuple, and the variant that wraps them, if any.
struct Items {
    variant: Option<&'static str>,
    items: Vec<ConfigValue>,
}

/// The entries of a map or struct, the variant that wraps them, if any, and a map key waiting
/// for its value.
struct Entries {
    variant: Option<&'static str>,
    entries: Vec<(String, ConfigValue)>,
    key: Option<String>,
}

type Result<T, E = ToValueError> = std::result::Result<T, E>;

fn string(text: impl Into<String>) -> ConfigValue {
    ConfigValue::Str(ConfigStr::literal(text))
}

/// `value` under the single key `variant`, serde's externally tagged form.
fn tagged(variant: Option<&'static str>, value: ConfigValue) -> ConfigValue {
    match variant {
        Some(variant) => ConfigValue::Table(vec![(variant.to_string(), value)]),
        None => value,
    }
}

/// A map key as text: a string, an integer or a bool.
fn key_text(key: ConfigValue) -> Result<String> {
    match key {
        ConfigValue::Str(text) => text.as_literal().map(str::to_string).ok_or(ToValueError),
        ConfigValue::Int(int) => Ok(int.to_string()),
        ConfigValue::Bool(boolean) => Ok(boolean.to_string()),
        _ => Err(ToValueError),
    }
}

/// Serializer methods that widen each integer type to the tree's `i128`.
macro_rules! widen_ints {
    ($($method:ident: $int:ty),+ $(,)?) => {
        $(
            fn $method(self, v: $int) -> Result<ConfigValue> {
                self.serialize_i128(v.into())
            }
        )+
    };
}

impl Serializer for ValueSerializer {
    type Ok = ConfigValue;
    type Error = ToValueError;
    type SerializeSeq = Items;
    type SerializeTuple = Items;
    type SerializeTupleStruct = Items;
    type SerializeTupleVariant = Items;
    type SerializeMap = Entries;
    type SerializeStruct = Entries;
    type SerializeStructVariant = Entries;

    widen_ints!(
        serialize_i8: i8,
        serialize_i16: i16,
        serialize_i32: i32,
        serialize_i64: i64,
        serialize_u8: u8,
        serialize_u16: u16,
        serialize_u32: u32,
        serialize_u64: u64,
    );

    fn serialize_bool(self, v: bool) -> Result<ConfigValue> {
        Ok(ConfigValue::Bool(v))
    }

    fn serialize_i128(self, v: i128) -> Result<ConfigValue> {
        Ok(ConfigValue::Int(v))
    }

    fn serialize_u128(self, v: u128) -> Result<ConfigValue> {
        i128::try_from(v)
            .map(ConfigValue::Int)
            .map_err(|_| ToValueError)
    }

    /// Widened through its shortest text, so `0.1_f32` is written as `0.1`, not as the nearest
    /// `f64`.
    fn serialize_f32(self, v: f32) -> Result<ConfigValue> {
        let wide = v.to_string().parse().unwrap_or(f64::from(v));

        Ok(ConfigValue::Float(wide))
    }

    fn serialize_f64(self, v: f64) -> Result<ConfigValue> {
        Ok(ConfigValue::Float(v))
    }

    fn serialize_char(self, v: char) -> Result<ConfigValue> {
        Ok(string(v))
    }

    fn serialize_str(self, v: &str) -> Result<ConfigValue> {
        Ok(string(v))
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<ConfigValue> {
        let bytes = v.iter().map(|byte| ConfigValue::Int((*byte).into()));

        Ok(ConfigValue::Array(bytes.collect()))
    }

    fn serialize_none(self) -> Result<ConfigValue> {
        Ok(ConfigValue::Null)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<ConfigValue> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<ConfigValue> {
        Ok(ConfigValue::Null)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<ConfigValue> {
        Ok(ConfigValue::Null)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<ConfigValue> {
        Ok(string(variant))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<ConfigValue> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<ConfigValue> {
        Ok(tagged(Some(variant), value.serialize(self)?))
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<Items> {
        Ok(Items::new(None, len.unwrap_or(0)))
    }

    fn serialize_tuple(self, len: usize) -> Result<Items> {
        Ok(Items::new(None, len))
    }

    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<Items> {
        Ok(Items::new(None, len))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Items> {
        Ok(Items::new(Some(variant), len))
    }

    fn serialize_map(self, len: Option<usize>) -> Result<Entries> {
        Ok(Entries::new(None, len.unwrap_or(0)))
    }

    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<Entries> {
        Ok(Entries::new(None, len))
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Entries> {
        Ok(Entries::new(Some(variant), len))
    }
}

impl Items {
    fn new(variant: Option<&'static str>, len: usize) -> Self {
        Self {
            variant,
            items: Vec::with_capacity(len),
        }
    }

    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.items.push(value.serialize(ValueSerializer)?);

        Ok(())
    }

    fn finish(self) -> Result<ConfigValue> {
        Ok(tagged(self.variant, ConfigValue::Array(self.items)))
    }
}

impl Entries {
    fn new(variant: Option<&'static str>, len: usize) -> Self {
        Self {
            variant,
            entries: Vec::with_capacity(len),
            key: None,
        }
    }

    /// Sets `key` to `value`, replacing an earlier entry of the same key, as a document keeps
    /// only one.
    fn insert<T: Serialize + ?Sized>(&mut self, key: String, value: &T) -> Result<()> {
        let value = value.serialize(ValueSerializer)?;

        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = value,
            None => self.entries.push((key, value)),
        }

        Ok(())
    }

    fn finish(self) -> Result<ConfigValue> {
        Ok(tagged(self.variant, ConfigValue::Table(self.entries)))
    }
}

/// Implements the sequence traits serde names for [`Items`].
macro_rules! serialize_items {
    ($($trait:ident :: $method:ident),+) => {
        $(
            impl ser::$trait for Items {
                type Ok = ConfigValue;
                type Error = ToValueError;

                fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
                    self.push(value)
                }

                fn end(self) -> Result<ConfigValue> {
                    self.finish()
                }
            }
        )+
    };
}

serialize_items!(
    SerializeSeq::serialize_element,
    SerializeTuple::serialize_element,
    SerializeTupleStruct::serialize_field,
    SerializeTupleVariant::serialize_field
);

impl ser::SerializeMap for Entries {
    type Ok = ConfigValue;
    type Error = ToValueError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        self.key = Some(key_text(key.serialize(ValueSerializer)?)?);

        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let key = self.key.take().ok_or(ToValueError)?;

        self.insert(key, value)
    }

    fn end(self) -> Result<ConfigValue> {
        self.finish()
    }
}

/// Implements the struct traits serde names for [`Entries`].
macro_rules! serialize_fields {
    ($($trait:ident),+) => {
        $(
            impl ser::$trait for Entries {
                type Ok = ConfigValue;
                type Error = ToValueError;

                fn serialize_field<T: Serialize + ?Sized>(
                    &mut self,
                    key: &'static str,
                    value: &T,
                ) -> Result<()> {
                    self.insert(key.to_string(), value)
                }

                fn end(self) -> Result<ConfigValue> {
                    self.finish()
                }
            }
        )+
    };
}

serialize_fields!(SerializeStruct, SerializeStructVariant);

#[cfg(test)]
mod tests;
