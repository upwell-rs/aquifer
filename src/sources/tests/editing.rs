//! `Lines` and `Pairs` write back, so a reloader over them has the write API.

use super::{Lines, Pairs};
use crate::format::{Edit, Encode, Format, FormatError, Rewrite, Value};

/// A flat table of strings as `key{separator}value` lines.
fn encode<F: Format>(value: &Value, separator: &str) -> Result<Vec<u8>, FormatError> {
    let unsupported = || FormatError::data(F::ID).with_reason("not a flat table of strings");
    let Value::Map(entries) = value else {
        return Err(unsupported());
    };
    let mut text = String::new();

    for (key, item) in entries {
        let Value::Str(item) = item else {
            return Err(unsupported().with_path(key.clone()));
        };

        text.push_str(&format!("{key}{separator}{item}\n"));
    }

    Ok(text.into_bytes())
}

impl Encode<Value> for Lines {
    fn encode(value: &Value) -> Result<Vec<u8>, FormatError> {
        encode::<Self>(value, "=")
    }
}

impl Edit for Lines {
    type Document = Rewrite<Self, Self>;

    fn open(text: &str) -> Result<Self::Document, FormatError> {
        Rewrite::open(text)
    }
}

impl Encode<Value> for Pairs {
    fn encode(value: &Value) -> Result<Vec<u8>, FormatError> {
        encode::<Self>(value, ":")
    }
}

impl Edit for Pairs {
    type Document = Rewrite<Self, Self>;

    fn open(text: &str) -> Result<Self::Document, FormatError> {
        Rewrite::open(text)
    }
}
