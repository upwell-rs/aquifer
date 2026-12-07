//! A borrowed, `'static` mirror of the value tree, which compiled-in config is built from.

use super::{ConfigStr, ConfigValue};

/// A [`ConfigValue`] tree held in `'static` data, so a config file parsed at compile time can
/// be embedded as a `static` and turned into a tree with [`to_value`](Self::to_value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StaticValue {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    /// The string's source text, as [`ConfigStr::to_source`] writes it: `${…}` placeholders
    /// and `$$` escapes are read again by [`to_value`](Self::to_value).
    Str(&'static str),
    Array(&'static [StaticValue]),
    /// An ordered table, as [`ConfigValue::Table`].
    Table(&'static [(&'static str, StaticValue)]),
}

impl StaticValue {
    /// The owned tree: each variant becomes the [`ConfigValue`] variant of the same name, table
    /// order is kept, and each string's placeholders are parsed again.
    ///
    /// A `Str` whose text is not a valid template (an unterminated `${`) becomes a literal leaf
    /// of exactly that text, so this never fails. `aquifer::defaults!` only emits text it has
    /// parsed; only a hand-written `StaticValue` can hold such a string.
    pub fn to_value(&self) -> ConfigValue {
        match *self {
            Self::Null => ConfigValue::Null,
            Self::Bool(value) => ConfigValue::Bool(value),
            Self::Int(value) => ConfigValue::Int(value),
            Self::Float(value) => ConfigValue::Float(value),
            Self::Str(source) => ConfigValue::Str(
                ConfigStr::parse(source).unwrap_or_else(|_| ConfigStr::literal(source)),
            ),
            Self::Array(items) => ConfigValue::Array(items.iter().map(Self::to_value).collect()),
            Self::Table(entries) => ConfigValue::Table(
                entries
                    .iter()
                    .map(|(key, value)| ((*key).to_string(), value.to_value()))
                    .collect(),
            ),
        }
    }
}

#[cfg(test)]
mod tests;
