//! Verification: an editor whose output does not read back as the edit writes nothing.

use tempfile::TempDir;

use crate::format::{Document, Edit, Format, FormatId};
use crate::sources::File;
use crate::sources::tests::{Lines, write};
use crate::write::{WriteError, WriteErrorKind};
use crate::{ConfigManager, ConfigValue, ParseError, Reloader, TemplateError};

/// Reads like [`Lines`], but its editor drops every edit and returns the text it opened.
struct Forgetful;

impl Format for Forgetful {
    const ID: FormatId = FormatId::new("forgetful");
    const EXTENSIONS: &'static [&'static str] = &["lines"];

    fn parse(text: &str) -> Result<ConfigValue, ParseError> {
        Lines::parse(text)
    }
}

/// The document of [`Forgetful`]: the opened text, unchanged by any edit.
struct Unchanged(String);

impl Document for Unchanged {
    fn set(&mut self, _path: &[&str], _value: &ConfigValue) -> Result<(), WriteError> {
        Ok(())
    }

    fn remove(&mut self, _path: &[&str]) -> Result<bool, WriteError> {
        Ok(true)
    }

    fn finish(self) -> Result<String, WriteError> {
        Ok(self.0)
    }
}

impl Edit for Forgetful {
    type Document = Unchanged;

    fn open(text: &str) -> Result<Self::Document, TemplateError> {
        Ok(Unchanged(text.to_string()))
    }
}

#[test]
fn an_edit_that_does_not_read_back_as_recorded_is_not_written() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.lines", "name = old\n");
    let manager = ConfigManager::builder()
        .formats::<Forgetful>()
        .source(File::new(&path, Forgetful).writable())
        .load()
        .expect("the load succeeds");
    let reloader = Reloader::new(manager);

    let failed = reloader.edit_file(|file| file.set("name", "new"));

    assert!(matches!(
        failed.expect_err("the editor dropped the edit").kind(),
        WriteErrorKind::Verify { target } if target.path == path
    ));
    assert_eq!(
        std::fs::read_to_string(&path).expect("read the file"),
        "name = old\n"
    );
    assert_eq!(
        reloader.get::<String>("name").expect("the committed tree"),
        "old"
    );
}
