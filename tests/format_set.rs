//! A third-party format composed with the built-in ones as `Cons<TestFormat, Enabled>`.
//!
//! It runs with no features (`just features`, where `Enabled` is `Nil`), with the default
//! features and with all of them, so the set compiles and loads whatever `Enabled` holds.

use std::fs;
use std::path::Path;

use aquifer::sources::Origin;
use aquifer::{
    ConfigFormats, ConfigManager, Cons, Decode, Enabled, Files, Format, FormatError, FormatId,
    Reloader,
};
use serde::de::DeserializeOwned;
use serde::de::value::{Error as ValueError, MapDeserializer};
use tempfile::TempDir;

/// `key = value` lines, each value a string leaf.
struct TestFormat;

impl Format for TestFormat {
    const ID: FormatId = FormatId::new("test");
    const EXTENSIONS: &'static [&'static str] = &["test"];
}

impl<T: DeserializeOwned> Decode<T> for TestFormat {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        decode_lines(Self::ID, bytes)
    }
}

/// The line format again, claiming `.toml` under its own id.
struct Shadow;

impl Format for Shadow {
    const ID: FormatId = FormatId::new("shadow");
    const EXTENSIONS: &'static [&'static str] = &["toml"];
}

impl<T: DeserializeOwned> Decode<T> for Shadow {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        decode_lines(Self::ID, bytes)
    }
}

/// The user's set: the test format ahead of every enabled built-in format.
type Mine = Cons<TestFormat, Enabled>;

fn decode_lines<T: DeserializeOwned>(format: FormatId, bytes: &[u8]) -> Result<T, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::syntax(format))?;
    let entries = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (key, value) = line.split_once('=').expect("a `key = value` line");

            (key.trim(), value.trim())
        });

    T::deserialize(MapDeserializer::<_, ValueError>::new(entries))
        .map_err(|_| FormatError::data(format))
}

fn config_dir(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().expect("a temporary directory");

    for (name, text) in files {
        fs::write(dir.path().join(name), text).expect("the fixture file is written");
    }

    dir
}

fn load<S: ConfigFormats>(dir: &Path) -> ConfigManager<S> {
    ConfigManager::builder()
        .formats::<S>()
        .plan(Files::new(dir, "application"))
        .load()
        .expect("the directory loads")
}

#[test]
fn a_set_headed_by_a_custom_format_loads_its_files() {
    let dir = config_dir(&[("application.test", "name = custom\n")]);

    let manager = load::<Mine>(dir.path());

    assert_eq!(
        manager.get::<String>("name").expect("name is set"),
        "custom"
    );
    assert_eq!(
        manager.sources(),
        [Origin::File(dir.path().join("application.test"))]
    );
}

#[test]
fn an_in_memory_document_parses_with_the_head_of_the_set() {
    let manager = ConfigManager::<Mine>::from_str("name = custom\n").expect("the document parses");

    assert_eq!(
        manager.get::<String>("name").expect("name is set"),
        "custom"
    );
}

#[test]
fn a_reload_reads_with_the_set_the_manager_was_loaded_with() {
    let dir = config_dir(&[("application.test", "name = before\n")]);

    let reloader = Reloader::new(load::<Mine>(dir.path()));
    fs::write(dir.path().join("application.test"), "name = after\n").expect("the file is edited");

    reloader.reload().expect("the reload reads the edited file");

    assert_eq!(
        reloader.get::<String>("name").expect("name is set"),
        "after"
    );
}

#[test]
fn a_custom_format_claiming_toml_replaces_the_built_in_parser() {
    let dir = config_dir(&[("application.toml", "name = shadowed\n")]);

    let manager = load::<Cons<Shadow, Enabled>>(dir.path());

    assert_eq!(
        manager.get::<String>("name").expect("name is set"),
        "shadowed"
    );
}

#[cfg(feature = "toml")]
#[test]
fn a_format_already_in_the_set_reads_its_files_once() {
    let dir = config_dir(&[("application.toml", "name = \"once\"\n")]);

    let manager = load::<Cons<aquifer::Toml, Enabled>>(dir.path());

    assert_eq!(
        manager.sources(),
        [Origin::File(dir.path().join("application.toml"))]
    );
}
