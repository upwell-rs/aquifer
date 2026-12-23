//! A reloader whose formats cannot edit has no `edit_file`.

use aquifer::format::{Cons, Decode, Format, FormatError, FormatId, Nil};
use aquifer::{ConfigManager, Reloader};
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

fn main() {
    let reloader = Reloader::new(ConfigManager::<Cons<NoEdit, Nil>>::empty());

    let _ = reloader.edit_file(|file| file.set("mode", "dark"));
}
