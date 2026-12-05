use std::borrow::Cow;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tempfile::TempDir;

use super::{Lines, Pairs, table, write};
use crate::WatchHint;
use crate::format::Nil;
use crate::managed::ConfigErrorKind;
use crate::sources::Memory;
use crate::sources::origin::{Origin, Presence};
use crate::sources::source::File;
use crate::sources::source::Source;

/// A `.lines` file read through the set of [`Lines`] alone.
fn lines_file(path: &Path) -> File<Lines> {
    File::by_extension(path).expect("lines claims .lines")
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
    let path = write(dir.path(), "app.lines", "name = aquifer\n");

    let file = lines_file(&path);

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

    let required = lines_file(&path);
    let optional = lines_file(&path).optional();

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
fn file_parse_failure_reports_its_origin() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "broken.lines", "no separator\n");

    let file = lines_file(&path);

    let error = file.read().expect_err("a malformed file fails");

    assert!(
        matches!(error.kind(), ConfigErrorKind::Parse { origin, .. } if *origin == Origin::File(path)),
        "{error:?}"
    );
}

#[test]
fn file_unreadable_is_io() {
    let dir = TempDir::new().expect("create a temp dir");
    let folder = dir.path().join("folder.lines");

    std::fs::create_dir(&folder).expect("create the folder");

    let file = lines_file(&folder);

    let error = file.read().expect_err("a directory is not a readable file");

    assert!(
        matches!(error.kind(), ConfigErrorKind::Io { path, source } if *path == folder && source.kind() != ErrorKind::NotFound),
        "{error:?}"
    );
}

#[test]
fn by_extension_picks_the_claiming_format() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "app.lines", "port = 8080\n");

    let file = File::<(Lines,)>::by_extension(&path).expect("lines claims .lines");

    assert_eq!(
        file.read().expect("read the file"),
        Some(table(&[("port", "8080")]))
    );
    assert_eq!(file.presence(), Presence::Required);
}

#[test]
fn by_extension_parses_with_the_first_claimant_of_the_set() {
    let dir = TempDir::new().expect("create a temp dir");
    let lines = write(dir.path(), "app.lines", "port = 8080\n");
    let pairs = write(dir.path(), "app.pairs", "port: 9090\n");

    let lines_first = File::<(Lines, Pairs)>::by_extension(&lines).expect("a claimed extension");
    let pairs_first = File::<(Pairs, Lines)>::by_extension(&lines).expect("a claimed extension");
    let only_pairs = File::<(Lines, Pairs)>::by_extension(&pairs).expect("a claimed extension");

    assert_eq!(
        lines_first.read().expect("Lines parses key=value"),
        Some(table(&[("port", "8080")]))
    );
    assert!(
        matches!(pairs_first.read(), Err(ref error) if matches!(error.kind(), ConfigErrorKind::Parse { .. })),
        "Pairs claims .lines first in this set and rejects key=value"
    );
    assert_eq!(
        only_pairs.read().expect("Pairs parses key:value"),
        Some(table(&[("port", "9090")]))
    );
}

#[test]
fn by_extension_without_a_claim_is_unsupported() {
    let cases = [PathBuf::from("app"), PathBuf::from("app.unknown")];

    for path in cases {
        let error = File::<(Lines,)>::by_extension(&path).expect_err("no format claims the path");

        assert!(
            matches!(error.kind(), ConfigErrorKind::UnsupportedFormat { path: reported } if *reported == path),
            "{path:?}: {error:?}"
        );
    }

    assert!(
        File::<Nil>::by_extension("app.lines").is_err(),
        "an empty set claims nothing"
    );
}

#[test]
fn optional_changes_only_presence() {
    let path = PathBuf::from("app.lines");

    let required = lines_file(&path);
    let optional = lines_file(&path).optional();

    assert_eq!(required.presence(), Presence::Required);
    assert_eq!(optional.presence(), Presence::Optional);
    assert_eq!(optional.origin(), required.origin());
}

#[test]
fn memory_parses_at_each_read() {
    let memory = Memory::<Lines>::first("mode = fast\n");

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
    let memory = Memory::<Lines>::first("no separator\n");

    let error = memory.read().expect_err("malformed text fails");

    assert!(
        matches!(error.kind(), ConfigErrorKind::Parse { origin, .. } if origin.to_string() == "<in-memory>"),
        "{error:?}"
    );
}

#[test]
fn memory_parses_with_the_first_format_of_its_set() {
    let pairs_first = Memory::<(Pairs, Lines)>::first("mode: fast\n");
    let empty = Memory::<Nil>::first("mode = fast\n");

    assert_eq!(
        pairs_first.read().expect("Pairs parses key:value"),
        Some(table(&[("mode", "fast")]))
    );
    assert!(
        matches!(empty.read(), Err(ref error) if matches!(error.kind(), ConfigErrorKind::UnsupportedFormat { path } if path == Path::new("<in-memory>"))),
        "an empty set has no format to parse with"
    );
}

#[test]
fn custom_origin_displays_kind_and_name() {
    let origin = Origin::Custom {
        kind: "consul",
        name: "app/config".to_string(),
    };

    assert_eq!(origin.to_string(), "consul:app/config");
    assert_eq!(origin.path(), None);
}

#[test]
fn file_new_parses_with_its_format_whatever_the_extension() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "app.conf", "name = aquifer\n");

    let file: File<Lines> = File::new(&path, Lines);

    assert_eq!(file.presence(), Presence::Required);
    assert_eq!(
        file.read().expect("read the file"),
        Some(table(&[("name", "aquifer")]))
    );
}

#[test]
fn memory_new_parses_with_its_format() {
    let memory: Memory<Lines> = Memory::new(Lines, "mode = fast\n");

    assert_eq!(
        memory.read().expect("read the document"),
        Some(table(&[("mode", "fast")]))
    );
}

#[test]
fn memory_labelled_reports_its_label() {
    let memory = Memory::new(Lines, "no separator\n").labelled("defaults");

    let error = memory.read().expect_err("malformed text fails");

    assert_eq!(memory.origin(), &Origin::Memory(Cow::Borrowed("defaults")));
    assert!(
        matches!(error.kind(), ConfigErrorKind::Parse { origin, .. } if origin.to_string() == "defaults"),
        "{error:?}"
    );
}

#[test]
fn memory_tree_reads_its_tree() {
    let tree = table(&[("mode", "fast")]);

    let memory: Memory<Nil> = Memory::tree(tree.clone());

    assert_eq!(
        memory.origin(),
        &Origin::Memory(Cow::Borrowed("<in-memory>"))
    );
    assert_eq!(memory.read().expect("first read"), Some(tree.clone()));
    assert_eq!(memory.read().expect("second read"), Some(tree));
}

#[test]
fn a_shared_source_reads_through_its_arc() {
    let shared: Arc<dyn Source> = Arc::new(File::new("absent.lines", Lines).optional());

    assert_eq!(
        shared.origin(),
        &Origin::File(PathBuf::from("absent.lines"))
    );
    assert_eq!(shared.presence(), Presence::Optional);
    assert_eq!(
        Source::read(&shared).expect("an absent file is no error"),
        None
    );
}

#[test]
fn a_file_is_watched_whether_or_not_it_exists() {
    let dir = TempDir::new().expect("create a temp dir");
    let present = write(dir.path(), "app.lines", "name = aquifer\n");
    let absent = dir.path().join("app-dev.lines");

    let present_hint = File::new(&present, Lines).watch();
    let absent_hint = File::new(&absent, Lines).optional().watch();

    assert_eq!(present_hint, Some(WatchHint::File(present)));
    assert_eq!(absent_hint, Some(WatchHint::File(absent)));
}

#[test]
fn a_memory_document_is_not_watched() {
    let memory = Memory::new(Lines, "name = aquifer\n");

    assert_eq!(memory.watch(), None);
}

#[test]
fn a_shared_source_is_watched_through_its_arc() {
    let shared: Arc<dyn Source> = Arc::new(File::new("absent.lines", Lines));

    assert_eq!(
        Source::watch(&shared),
        Some(WatchHint::File(PathBuf::from("absent.lines")))
    );
}
