//! A self-describing serde document read into the shared tree, for the formats whose parser is a
//! serde deserializer (JSON, JSON5, RON). Strings are kept raw while the parser runs and parsed
//! for placeholders afterwards, so a parser error and a placeholder error stay apart.

use std::fmt;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::{ConfigStr, ConfigValue, ParseError};

/// A parsed document before its string leaves are parsed for placeholders.
#[derive(Debug, PartialEq)]
pub enum Raw {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Array(Vec<Raw>),
    /// Keys in document order; a repeated key keeps its first position and its last value.
    Table(Vec<(String, Raw)>),
}

impl Raw {
    /// The shared tree, parsing `${…}` in every string leaf. An error names the leaf's key.
    pub fn into_value(self) -> Result<ConfigValue, ParseError> {
        let value = match self {
            Self::Null => ConfigValue::Null,
            Self::Bool(b) => ConfigValue::Bool(b),
            Self::Int(i) => ConfigValue::Int(i),
            Self::Float(f) => ConfigValue::Float(f),
            Self::Str(s) => ConfigValue::Str(ConfigStr::parse(&s)?),
            Self::Array(items) => ConfigValue::Array(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| {
                        item.into_value().map_err(|error| error.under_index(index))
                    })
                    .collect::<Result<_, _>>()?,
            ),
            Self::Table(entries) => ConfigValue::Table(
                entries
                    .into_iter()
                    .map(|(key, item)| match item.into_value() {
                        Ok(item) => Ok((key, item)),
                        Err(error) => Err(error.under_key(&key)),
                    })
                    .collect::<Result<_, ParseError>>()?,
            ),
        };

        Ok(value)
    }
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(RawVisitor)
    }
}

/// The visitor that reads any self-describing value into a [`Raw`].
struct RawVisitor;

impl<'de> Visitor<'de> for RawVisitor {
    type Value = Raw;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a config value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Raw, E> {
        Ok(Raw::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Raw, E> {
        Ok(Raw::Int(i128::from(value)))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Raw, E> {
        Ok(Raw::Int(i128::from(value)))
    }

    fn visit_u128<E: de::Error>(self, value: u128) -> Result<Raw, E> {
        i128::try_from(value)
            .map(Raw::Int)
            .map_err(|_| E::custom("an integer is too large for a config value"))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Raw, E> {
        Ok(Raw::Float(value))
    }

    fn visit_char<E>(self, value: char) -> Result<Raw, E> {
        Ok(Raw::Str(value.to_string()))
    }

    fn visit_str<E>(self, value: &str) -> Result<Raw, E> {
        Ok(Raw::Str(value.to_string()))
    }

    fn visit_string<E>(self, value: String) -> Result<Raw, E> {
        Ok(Raw::Str(value))
    }

    fn visit_unit<E>(self) -> Result<Raw, E> {
        Ok(Raw::Null)
    }

    fn visit_none<E>(self) -> Result<Raw, E> {
        Ok(Raw::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Raw, D::Error> {
        Raw::deserialize(deserializer)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<Raw, D::Error> {
        Raw::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Raw, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));

        while let Some(item) = seq.next_element()? {
            items.push(item);
        }

        Ok(Raw::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Raw, A::Error> {
        let mut entries: Vec<(String, Raw)> = Vec::with_capacity(map.size_hint().unwrap_or(0));

        while let Some((Key(key), item)) = map.next_entry()? {
            match entries.iter_mut().find(|(existing, _)| *existing == key) {
                Some(entry) => entry.1 = item,
                None => entries.push((key, item)),
            }
        }

        Ok(Raw::Table(entries))
    }
}

/// A table key: a string, or a scalar in its natural text (RON allows non-string keys).
struct Key(String);

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(KeyVisitor)
    }
}

/// The visitor that reads a table key into a [`Key`].
struct KeyVisitor;

impl Visitor<'_> for KeyVisitor {
    type Value = Key;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a string or scalar table key")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Key, E> {
        Ok(Key(value.to_string()))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Key, E> {
        Ok(Key(value.to_string()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Key, E> {
        Ok(Key(value.to_string()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Key, E> {
        Ok(Key(value.to_string()))
    }

    fn visit_char<E>(self, value: char) -> Result<Key, E> {
        Ok(Key(value.to_string()))
    }

    fn visit_str<E>(self, value: &str) -> Result<Key, E> {
        Ok(Key(value.to_string()))
    }

    fn visit_string<E>(self, value: String) -> Result<Key, E> {
        Ok(Key(value))
    }
}
