use std::borrow::Cow;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{Lines, table, write};
use crate::format::{AnyFormat, Formats, Nil};
use crate::managed::ConfigError;
use crate::sources::origin::{Origin, Presence};
use crate::sources::source::Source;
use crate::sources::{File, Memory};

fn lines() -> AnyFormat {
    AnyFormat::of::<Lines>()
}

fn lines_only() -> Formats {
    Formats::of::<(Lines,)>()
}

#[test]
fn origin_displays_path_or_label() {
    let file = Origin::File(PathBuf::from("conf/app.toml"));
    let memory = Origin::Memory(Cow::Borrowed("<in-memory>"));

    assert_eq!(
        file.to_string(),
        Path::new("conf/app.toml").display().to_string()
    );
    assert_eq!(memory.to_string(), "<in-memory>");
}

#[test]
fn origin_path_is_only_for_files() {
    let file = Origin::File(PathBuf::from("app.toml"));
    let memory = Origin::Memory(Cow::Borrowed("<in-memory>"));

    assert_eq!(file.path(), Some(Path::new("app.toml")));
    assert_eq!(memory.path(), None);
}

#[test]
fn file_reads_and_parses_its_format() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "app.conf", "name = aquifer\n");

    let file = File::with_format(&path, lines());

    assert_eq!(file.origin(), &Origin::File(path));
    assert_eq!(
        file.read().expect("read the file"),
        Some(table(&[("name", "aquifer")]))
    );
}

#[test]
fn file_absent_is_none_whatever_its_presence() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("absent.lines");

    let required = File::with_format(&path, lines());
    let optional = File::with_format(&path, lines()).optional();

    assert!(
        required
            .read()
            .expect("an absent file is not an error")
            .is_none()
    );
    assert!(
        optional
            .read()
            .expect("an absent file is not an error")
            .is_none()
    );
}

#[test]
fn file_parse_failure_reports_its_path() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "broken.lines", "no separator\n");

    let file = File::with_format(&path, lines());

    let error = file.read().expect_err("a malformed file fails");

    assert!(
        matches!(&error, ConfigError::Parse { path: reported, .. } if *reported == path),
        "{error:?}"
    );
}

#[test]
fn file_unreadable_is_io() {
    let dir = TempDir::new().expect("create a temp dir");

    let file = File::with_format(dir.path(), lines());

    let error = file.read().expect_err("a directory is not a readable file");

    assert!(
        matches!(&error, ConfigError::Io { path, source } if path == dir.path() && source.kind() != ErrorKind::NotFound),
        "{error:?}"
    );
}

#[test]
fn by_extension_picks_the_claiming_format() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "app.lines", "port = 8080\n");

    let file = File::by_extension(&path, &lines_only()).expect("lines claims .lines");

    assert_eq!(
        file.read().expect("read the file"),
        Some(table(&[("port", "8080")]))
    );
    assert_eq!(file.presence(), Presence::Required);
}

#[test]
fn by_extension_without_a_claim_is_unsupported() {
    let cases = [PathBuf::from("app"), PathBuf::from("app.unknown")];

    for path in cases {
        let error =
            File::by_extension(&path, &lines_only()).expect_err("no format claims the path");

        assert!(
            matches!(&error, ConfigError::UnsupportedFormat { path: reported } if *reported == path),
            "{path:?}: {error:?}"
        );
    }

    assert!(
        File::by_extension("app.lines", &Formats::of::<Nil>()).is_err(),
        "an empty set claims nothing"
    );
}

#[test]
fn optional_changes_only_presence() {
    let path = PathBuf::from("app.lines");

    let required = File::with_format(&path, lines());
    let optional = File::with_format(&path, lines()).optional();

    assert_eq!(required.presence(), Presence::Required);
    assert_eq!(optional.presence(), Presence::Optional);
    assert_eq!(optional.origin(), required.origin());
}

#[test]
fn memory_parses_at_each_read() {
    let memory = Memory::with_format(lines(), "mode = fast\n");

    assert_eq!(
        memory.origin(),
        &Origin::Memory(Cow::Borrowed("<in-memory>"))
    );
    assert_eq!(memory.presence(), Presence::Required);

    assert_eq!(
        memory.read().expect("first read"),
        Some(table(&[("mode", "fast")]))
    );
    assert_eq!(
        memory.read().expect("second read"),
        Some(table(&[("mode", "fast")]))
    );
}

#[test]
fn memory_parse_failure_reports_in_memory() {
    let memory = Memory::with_format(lines(), "no separator\n");

    let error = memory.read().expect_err("malformed text fails");

    assert!(
        matches!(&error, ConfigError::Parse { path, .. } if path == Path::new("<in-memory>")),
        "{error:?}"
    );
}
