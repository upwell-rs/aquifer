//! Verification: an editor whose output does not read back as the edit writes nothing.

use serde::de::DeserializeOwned;
use tempfile::TempDir;

use super::{reloader, text};
use crate::format::{Decode, Document, Edit, Format, FormatError, FormatId, Value};
use crate::sources::File;
use crate::sources::tests::{Lines, write};
use crate::write::WriteErrorKind;

/// Reads like [`Lines`], but its editor drops every edit and returns the text it opened.
struct Forgetful;

impl Format for Forgetful {
    const ID: FormatId = FormatId::new("forgetful");
    const EXTENSIONS: &'static [&'static str] = &["lines"];
}

impl<T: DeserializeOwned> Decode<T> for Forgetful {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        Lines::decode(bytes)
    }
}

/// The document of [`Forgetful`]: the opened text, unchanged by any edit.
struct Unchanged(String);

impl Document for Unchanged {
    fn set(&mut self, _path: &[&str], _value: &Value) -> Result<(), FormatError> {
        Ok(())
    }

    fn remove(&mut self, _path: &[&str]) -> Result<bool, FormatError> {
        Ok(true)
    }

    fn finish(self) -> Result<String, FormatError> {
        Ok(self.0)
    }
}

impl Edit for Forgetful {
    type Document = Unchanged;

    fn open(text: &str) -> Result<Self::Document, FormatError> {
        Ok(Unchanged(text.to_string()))
    }
}

#[test]
fn an_edit_that_does_not_read_back_as_recorded_is_not_written() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.lines", "name = old\n");
    let reloader = reloader::<Forgetful>(File::new(&path, Forgetful).writable());

    let failed = reloader.edit_file(|file| file.set("name", "new"));

    assert!(matches!(
        failed.expect_err("the editor dropped the edit").kind(),
        WriteErrorKind::Verify { target } if target.path == path
    ));
    assert_eq!(text(&path), "name = old\n");
    assert_eq!(
        reloader.get::<String>("name").expect("the committed tree"),
        "old"
    );
}

#[cfg(feature = "ron")]
#[test]
fn a_string_set_over_a_ron_unit_variant_is_not_written() {
    let document = "(\n    mode: Dark,\n)\n";
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.ron", document);
    let reloader = reloader::<crate::Ron>(File::new(&path, crate::Ron).writable());

    let failed = reloader.edit_file(|file| file.set("mode", "Light"));

    assert!(matches!(
        failed.expect_err("a variant stays a variant").kind(),
        WriteErrorKind::Verify { target } if target.path == path
    ));
    assert_eq!(text(&path), document);
}
