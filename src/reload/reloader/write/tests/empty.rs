//! A file that holds no setting at all. One that loads can be edited like a new file, keeping its
//! comments; one that does not load is refused, and a file that spells out `null` is left to its
//! editor, which refuses it.

use tempfile::TempDir;

use super::{reloader, text};
use crate::format::{ConfigFormats, EditSet, Format};
use crate::sources::File;
use crate::sources::tests::write;

/// A file of `F` holding `empty` loads, so it is edited: a set keeps `comment`, and an edit that
/// changes nothing writes nothing.
#[cfg(any(feature = "toml", feature = "yaml"))]
fn assert_edited<F: Format + EditSet + ConfigFormats + Copy>(
    format: F,
    empty: &str,
    comment: &str,
) {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config", empty);
    let reloader = reloader::<F>(File::new(&path, format).writable());

    let report = reloader
        .edit_file(|file| file.remove("mode").map(drop))
        .expect("removing an absent key succeeds");

    assert!(!report.written, "{empty:?}");
    assert_eq!(text(&path), empty);

    let report = reloader
        .edit_file(|file| file.set("mode", "dark"))
        .expect("the edit commits");
    let written = text(&path);

    assert!(report.written, "{empty:?}");
    assert!(!report.created, "{empty:?}");
    assert!(written.contains(comment), "{written:?}");
    assert_eq!(
        reloader.get::<String>("mode").expect("the edit is live"),
        "dark"
    );
}

/// A file of `F` holding `empty` does not load, so an edit of it is refused, naming the file.
#[cfg(any(
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
fn assert_refused<F: Format + EditSet + ConfigFormats + Copy>(format: F, valid: &str, empty: &str) {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config", valid);
    let reloader = reloader::<F>(File::new(&path, format).writable());

    assert!(crate::format::parse::<F>(empty).is_err(), "{empty:?} loads");
    std::fs::write(&path, empty).expect("empty the file");

    let error = reloader
        .edit_file(|file| file.set("mode", "dark"))
        .expect_err("the file does not load");

    assert!(
        matches!(error.kind(), crate::write::WriteErrorKind::Parse { path: named, .. } if *named == path),
        "{empty:?}: {error:?}"
    );
    assert_eq!(text(&path), empty);
}

/// A file of `F` that spells out a null loads, but its editor sets no key in it.
#[cfg(any(
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
fn assert_null_refused<F: Format + EditSet + ConfigFormats + Copy>(format: F, nulls: &[&str]) {
    for null in nulls {
        let dir = TempDir::new().expect("create a temp dir");
        let path = write(dir.path(), "config", null);
        let reloader = reloader::<F>(File::new(&path, format).writable());

        let error = reloader
            .edit_file(|file| file.set("mode", "dark"))
            .expect_err("a null is not a table");

        assert!(
            matches!(error.kind(), crate::write::WriteErrorKind::Edit(edit) if edit.path() == Some("mode")),
            "{null:?}: {error:?}"
        );
        assert_eq!(text(&path), *null);
    }
}

/// Texts with no value that a format without an empty document refuses.
#[cfg(any(
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
const NOTHING: [&str; 3] = ["", " \n\t\n", "// only a comment\n"];

#[cfg(feature = "toml")]
#[test]
fn an_empty_toml_file_is_edited() {
    for (empty, comment) in [("", ""), (" \n\t\n", ""), ("# only a comment\n", "# only")] {
        assert_edited(crate::Toml, empty, comment);
    }
}

#[cfg(feature = "yaml")]
#[test]
fn an_empty_yaml_file_is_edited() {
    for (empty, comment) in [("", ""), (" \n\n", ""), ("# only a comment\n", "# only")] {
        assert_edited(crate::Yaml, empty, comment);
    }

    assert_refused(crate::Yaml, "mode: light\n", " \n\t\n");
    assert_null_refused(crate::Yaml, &["null\n", "~\n", "# c\nnull\n"]);
}

#[cfg(feature = "json")]
#[test]
fn an_empty_json_file_is_refused() {
    for empty in NOTHING {
        assert_refused(crate::Json, "{}", empty);
    }

    assert_null_refused(crate::Json, &["null\n"]);
}

#[cfg(feature = "sonic-rs")]
#[test]
fn an_empty_sonic_json_file_is_refused() {
    for empty in NOTHING {
        assert_refused(crate::SonicJson, "{}", empty);
    }

    assert_null_refused(crate::SonicJson, &["null\n"]);
}

#[cfg(feature = "json5")]
#[test]
fn an_empty_json5_file_is_refused() {
    for empty in NOTHING {
        assert_refused(crate::Json5, "{}", empty);
    }

    assert_null_refused(crate::Json5, &["null\n", "// c\nnull\n"]);
}

#[cfg(feature = "ron")]
#[test]
fn an_empty_ron_file_is_refused() {
    for empty in NOTHING {
        assert_refused(crate::Ron, "(mode: \"light\")\n", empty);
    }

    assert_null_refused(crate::Ron, &["()", "None", "// c\nnull\n"]);
}
