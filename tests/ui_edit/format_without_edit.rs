//! A set with a format that has no `Edit` is not an `EditSet`.

use aquifer::format::{Cons, Decode, EditSet, Format, FormatError, FormatId, Nil};
use serde::de::DeserializeOwned;

/// A format that reads, but cannot write settings back.
struct NoEdit;

impl Format for NoEdit {
    const ID: FormatId = FormatId::new("no-edit");
    const EXTENSIONS: &'static [&'static str] = &["no-edit"];
}

impl<T: DeserializeOwned> Decode<T> for NoEdit {
    fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
        Err(FormatError::unsupported(Self::ID))
    }
}

/// Stands in for the write-back API, which exists only on an `EditSet`.
fn writes_back<S: EditSet>() {}

fn main() {
    writes_back::<Cons<NoEdit, Nil>>();
}
