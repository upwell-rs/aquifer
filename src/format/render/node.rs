//! The shared tree as a serde document, the inverse of the formats' readers: what rendering and
//! editing write.

use serde::{Serialize, Serializer};

use crate::ConfigValue;

/// A node of the tree as serde sees it. A string leaf is written as its source text, so its
/// placeholders stay `${…}` and are never resolved.
pub(crate) struct Node<'a>(pub(crate) &'a ConfigValue);

impl Serialize for Node<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            ConfigValue::Null => serializer.serialize_none(),
            ConfigValue::Bool(b) => serializer.serialize_bool(*b),
            ConfigValue::Int(int) => serialize_int(*int, serializer),
            ConfigValue::Float(float) => serializer.serialize_f64(*float),
            ConfigValue::Str(text) => serializer.serialize_str(&text.to_source()),
            ConfigValue::Array(items) => serializer.collect_seq(items.iter().map(Node)),
            ConfigValue::Table(entries) => {
                serializer.collect_map(entries.iter().map(|(key, item)| (key, Node(item))))
            }
        }
    }
}

/// Writes `int` as the narrowest serde integer that holds it, which the format's reader gives
/// back as the same integer.
fn serialize_int<S: Serializer>(int: i128, serializer: S) -> Result<S::Ok, S::Error> {
    if let Ok(signed) = i64::try_from(int) {
        return serializer.serialize_i64(signed);
    }

    if let Ok(unsigned) = u64::try_from(int) {
        return serializer.serialize_u64(unsigned);
    }

    serializer.serialize_i128(int)
}
