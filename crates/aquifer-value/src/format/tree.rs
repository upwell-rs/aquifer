//! A self-describing serde document read into the shared tree, for every format. Strings are
//! kept raw while the parser runs and parsed for placeholders afterwards, so a parser error and
//! a placeholder error stay apart.

use std::error::Error;
use std::fmt;

use serde::de::{
    self, Deserialize, Deserializer, EnumAccess, IgnoredAny, MapAccess, SeqAccess, VariantAccess,
    Visitor,
};

use super::FormatError;
use crate::{ConfigStr, ConfigValue, ParseError, ParseErrorKind};

/// The key under which `toml`'s deserializer hands over a datetime, as a map of this one entry.
const TOML_DATETIME: &str = "$__toml_private_datetime";

/// The reason for a table that holds two keys with the same text.
const REPEATED_KEY: &str = "a table key is repeated";

/// The reason for a null table key.
const NULL_KEY: &str = "a table key is null";

/// The reason for an integer past what the format holds.
const INT_TOO_LARGE: &str = "an integer is too large";

/// The reason the tree itself had to reject a document that parsed, or `None` when `error` is
/// the parser's own. The parser wraps the tree's fixed message in its error, so the message is
/// looked for there, and only the fixed text is ever returned.
pub(super) fn rejection(error: &FormatError) -> Option<&'static str> {
    let message = error.source()?.to_string();

    [REPEATED_KEY, NULL_KEY, INT_TOO_LARGE]
        .into_iter()
        .find(|reason| message.contains(reason))
}

/// A parsed document before its string leaves are parsed for placeholders.
#[derive(Debug, PartialEq)]
pub enum Raw {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Array(Vec<Raw>),
    /// Keys in document order, no two with the same text.
    Table(Vec<(String, Raw)>),
    /// A table with a sequence or a map for a key, which has no text.
    ComplexKey,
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
            Self::ComplexKey => {
                return Err(ParseErrorKind::Message(
                    "a table key is a sequence or a map, not a scalar".to_string(),
                )
                .into());
            }
        };

        Ok(value)
    }
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Bounded::<{ u64::MAX }>::deserialize(deserializer).map(|Bounded(raw)| raw)
    }
}

/// A [`Raw`] tree whose integers are at most `MAX`; a larger one is an error where it stands.
pub struct Bounded<const MAX: u64>(pub(super) Raw);

/// A tree of a format whose integers are `i64`, such as TOML. `toml` reads larger ones, which
/// it could not write back.
pub type Narrow = Bounded<{ i64::MAX.unsigned_abs() }>;

impl<'de, const MAX: u64> Deserialize<'de> for Bounded<MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(RawVisitor::<MAX>).map(Self)
    }
}

/// The visitor that reads any self-describing value into a [`Raw`], with integers up to `MAX`.
struct RawVisitor<const MAX: u64>;

impl<'de, const MAX: u64> Visitor<'de> for RawVisitor<MAX> {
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

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Raw, E> {
        if value > MAX {
            return Err(E::custom(INT_TOO_LARGE));
        }

        Ok(Raw::Int(i128::from(value)))
    }

    fn visit_u128<E: de::Error>(self, value: u128) -> Result<Raw, E> {
        match u64::try_from(value) {
            Ok(value) => self.visit_u64(value),
            Err(_) => Err(E::custom(INT_TOO_LARGE)),
        }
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
        deserializer.deserialize_any(self)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<Raw, D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Raw, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));

        while let Some(Bounded::<MAX>(item)) = seq.next_element()? {
            items.push(item);
        }

        Ok(Raw::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Raw, A::Error> {
        let mut entries: Vec<(String, Raw)> = Vec::with_capacity(map.size_hint().unwrap_or(0));

        while let Some(key) = map.next_key()? {
            let Key::Text(key) = key else {
                map.next_value::<IgnoredAny>()?;
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}

                return Ok(Raw::ComplexKey);
            };

            if entries.iter().any(|(existing, _)| *existing == key) {
                return Err(de::Error::custom(REPEATED_KEY));
            }

            let Bounded::<MAX>(item) = map.next_value()?;
            entries.push((key, item));
        }

        match entries.as_mut_slice() {
            [(key, datetime @ Raw::Str(_))] if key == TOML_DATETIME => {
                Ok(std::mem::replace(datetime, Raw::Null))
            }
            _ => Ok(Raw::Table(entries)),
        }
    }

    /// A YAML value with a tag, which reads as the value without it.
    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Raw, A::Error> {
        let (_, content) = data.variant::<IgnoredAny>()?;
        let Bounded::<MAX>(value) = content.newtype_variant()?;

        Ok(value)
    }
}

/// A table key.
enum Key {
    /// A string, or a scalar in its natural text (YAML and RON allow non-string keys).
    Text(String),
    /// A sequence or a map.
    Complex,
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(KeyVisitor)
    }
}

/// The visitor that reads a table key into a [`Key`].
struct KeyVisitor;

impl<'de> Visitor<'de> for KeyVisitor {
    type Value = Key;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a string or scalar table key")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Key, E> {
        Ok(Key::Text(value.to_string()))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Key, E> {
        Ok(Key::Text(value.to_string()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Key, E> {
        Ok(Key::Text(value.to_string()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Key, E> {
        Ok(Key::Text(value.to_string()))
    }

    fn visit_char<E>(self, value: char) -> Result<Key, E> {
        Ok(Key::Text(value.to_string()))
    }

    fn visit_str<E>(self, value: &str) -> Result<Key, E> {
        Ok(Key::Text(value.to_string()))
    }

    fn visit_string<E>(self, value: String) -> Result<Key, E> {
        Ok(Key::Text(value))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Key, E> {
        Err(E::custom(NULL_KEY))
    }

    fn visit_none<E: de::Error>(self) -> Result<Key, E> {
        self.visit_unit()
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Key, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}

        Ok(Key::Complex)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Key, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}

        Ok(Key::Complex)
    }

    /// A tagged YAML key, which reads as the key without the tag.
    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Key, A::Error> {
        let (_, content) = data.variant::<IgnoredAny>()?;

        content.newtype_variant()
    }
}
