//! A `.json` file that `Json5` reads and `Json` writes: an edit reads the file as its source
//! does, so its comments load and stay, and only strict values are written.

use std::path::Path;

use tempfile::TempDir;

use crate::format::{ConfigFormats, EditSet};
use crate::sources::tests::write;
use crate::sources::{File, Source};
use crate::write::WriteErrorKind;
use crate::{ConfigManager, Json, Json5, Reloader};

/// A `.json` file only a JSON5 reader reads.
const COMMENTED: &str = "// Settings\n{\n  \"mode\": \"light\", // the mode\n  \"size\": 1,\n}\n";

fn reloader<S: EditSet + ConfigFormats>(source: impl Source + Clone) -> Reloader<S> {
    let manager = ConfigManager::builder()
        .formats::<S>()
        .source(source)
        .load()
        .expect("the load succeeds");

    Reloader::new(manager)
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read the file")
}

#[test]
fn an_edit_keeps_the_comments_and_writes_strict_values() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.json", COMMENTED);
    let source = File::<(Json5, Json)>::by_extension(&path).expect("both claim `.json`");
    let reloader = reloader::<(Json5, Json)>(source.writable());

    let report = reloader
        .edit_file(|file| {
            file.set("mode", "dark")?;
            file.set("added", "it's")
        })
        .expect("the edit commits");

    assert_eq!(report.target.format, <Json as crate::Format>::ID);
    assert_eq!(
        text(&path),
        "// Settings\n{\n  \"mode\": \"dark\", // the mode\n  \"size\": 1,\n  \"added\": \"it's\",\n}\n"
    );
    assert_eq!(
        reloader.get::<String>("mode").expect("the edit is live"),
        "dark"
    );

    let refused = reloader
        .edit_file(|file| file.set("ratio", &f64::INFINITY))
        .expect_err("JSON has no infinity, though its reader does");

    assert!(
        matches!(refused.kind(), WriteErrorKind::Edit(error) if error.path() == Some("ratio")),
        "{refused:?}"
    );
}

/// The source chose `Json`, so the file is strict JSON for it, whatever the set reads `.json`
/// files with.
#[test]
fn a_file_with_a_chosen_format_is_still_read_with_it() {
    let dir = TempDir::new().expect("create a temp dir");

    for name in ["config.json", "config"] {
        let path = write(dir.path(), name, "{\"mode\": \"light\"}");
        let reloader = reloader::<(Json5, Json)>(File::new(&path, Json).writable());

        reloader
            .edit_file(|file| file.set("mode", "dark"))
            .expect("the edit commits");
        assert_eq!(text(&path), "{\"mode\": \"dark\"}");

        std::fs::write(&path, COMMENTED).expect("add a comment");

        let error = reloader
            .edit_file(|file| file.set("mode", "dark"))
            .expect_err("strict JSON has no comments");

        assert!(
            matches!(error.kind(), WriteErrorKind::Parse { path: named, .. } if *named == path),
            "{error:?}"
        );
        assert_eq!(text(&path), COMMENTED);
    }
}

/// A source may read with a set of its own. When the reloader's lacks its reader, the format
/// that writes the file reads it, as strict as it is.
#[test]
fn a_reader_outside_the_reloaders_set_falls_back_to_the_writer() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.json", "{\"mode\": \"light\"}");
    let source = File::<(Json5, Json)>::by_extension(&path).expect("both claim `.json`");
    let reloader = reloader::<Json>(source.writable());

    reloader
        .edit_file(|file| file.set("mode", "dark"))
        .expect("the edit commits");
    assert_eq!(text(&path), "{\"mode\": \"dark\"}");

    std::fs::write(&path, COMMENTED).expect("add a comment");

    let error = reloader
        .edit_file(|file| file.set("mode", "dark"))
        .expect_err("the writer reads no comments");

    assert!(
        matches!(error.kind(), WriteErrorKind::Parse { .. }),
        "{error:?}"
    );
    assert_eq!(text(&path), COMMENTED);
}
