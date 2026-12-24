//! Files: searches, exact paths and the format each is read with.

#[cfg(feature = "profiles")]
mod profile;

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use tempfile::TempDir;

use super::{Files, Narrowing};
use crate::format::{Decode, Format, FormatError, FormatId};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::sources::engine::{Run, run};
use crate::sources::tests::{Lines, table, write};
use crate::sources::{FilePattern, Phase};
use crate::{ConfigValue, ResolverChain};

/// A second format with the `Lines` syntax, so a search has two extensions.
struct Other;

impl Format for Other {
    const ID: FormatId = FormatId::new("other");
    const EXTENSIONS: &'static [&'static str] = &["other"];
}

impl<T: DeserializeOwned> Decode<T> for Other {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        Lines::decode(bytes)
    }
}

/// The set every test here runs with: `.lines`, then `.other`.
type Both = (Lines, Other);

fn dashed() -> FilePattern {
    FilePattern::new("{base}-{name}").expect("the template is valid")
}

fn load<N: Narrowing>(files: Files<N>) -> Result<Run<Files<N>>, ConfigError> {
    run::<Both, _>(files, Phase::Load, &ResolverChain::empty(), None).map_err(ConfigError::from)
}

fn merged<N: Narrowing>(files: Files<N>) -> (ConfigValue, Vec<PathBuf>) {
    let run = load(files).expect("the run succeeds");
    let paths = run
        .origins
        .iter()
        .filter_map(|origin| origin.path())
        .map(Path::to_path_buf)
        .collect();

    (run.root, paths)
}

#[test]
fn new_requests_each_extension_in_search_order() {
    let dir = TempDir::new().expect("create a temp dir");
    let lines = write(dir.path(), "application.lines", "a = lines\nb = lines\n");
    let other = write(dir.path(), "application.other", "b = other\n");

    let (root, paths) = merged(Files::new(dir.path(), "application"));

    assert_eq!(
        root,
        table(&[("a", "lines"), ("b", "other")]),
        "the later extension wins a clash"
    );
    assert_eq!(paths, [lines, other]);
}

#[test]
fn new_in_a_missing_directory_finds_nothing() {
    let dir = TempDir::new().expect("create a temp dir");

    let (root, paths) = merged(Files::new(dir.path().join("absent"), "application"));

    assert_eq!(root, ConfigValue::Table(Vec::new()));
    assert!(paths.is_empty());
}

#[test]
fn named_resolves_the_pattern_beside_the_base() {
    let dir = TempDir::new().expect("create a temp dir");
    std::fs::create_dir(dir.path().join("dev")).expect("create a subdirectory");
    let dashed_file = write(dir.path(), "application-dev.lines", "a = dashed\n");
    let nested_file = write(&dir.path().join("dev"), "redis.other", "a = nested\n");

    let nested = FilePattern::new("{base}/{name}").expect("the template is valid");

    let (_, dashed_paths) =
        merged(Files::named(dir.path(), "application", &dashed(), "dev").expect("a valid name"));
    let (_, nested_paths) =
        merged(Files::named(dir.path(), "dev", &nested, "redis").expect("a valid name"));

    assert_eq!(dashed_paths, [dashed_file]);
    assert_eq!(nested_paths, [nested_file]);
    assert!(
        Files::named(dir.path(), "application", &dashed(), "../x").is_err(),
        "an invalid name has no files"
    );
}

#[test]
fn exact_is_required_and_picks_its_format() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "app.other", "a = 1\n");

    let (root, paths) = merged(Files::exact(&path));
    let missing = load(Files::exact(dir.path().join("gone.lines")))
        .err()
        .expect("a missing exact file fails");

    assert_eq!(root, table(&[("a", "1")]));
    assert_eq!(paths, [path]);
    assert!(
        matches!(missing.kind(), ConfigErrorKind::MissingSource { .. }),
        "{missing:?}"
    );
}

#[test]
fn exact_without_a_claiming_format_is_unsupported() {
    let dir = TempDir::new().expect("create a temp dir");
    let cases = [
        write(dir.path(), "app.unknown", "a = 1\n"),
        write(dir.path(), "app", "a = 1\n"),
    ];

    for path in cases {
        let error = load(Files::exact(&path))
            .err()
            .expect("no format claims the file");

        assert!(
            matches!(error.kind(), ConfigErrorKind::UnsupportedFormat { path: reported } if *reported == path),
            "{error:?}"
        );
    }
}

#[test]
fn base_is_dir_and_base_or_parent_and_stem() {
    let search = Files::new("conf", "application");
    let exact = Files::exact("conf/app.toml");

    assert_eq!(search.base(), (Path::new("conf"), "application"));
    assert_eq!(exact.base(), (Path::new("conf"), "app"));
}

#[test]
fn files_is_a_one_round_plan() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = 1\n");

    let first = load(Files::new(dir.path(), "application")).expect("the first run succeeds");
    let second = load(first.plan).expect("the stored plan runs again");

    assert_eq!(second.root, table(&[("a", "1")]));
    assert_eq!(second.origins.len(), 1);
}

#[test]
fn formats_narrow_the_search() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = lines\n");
    let other = write(dir.path(), "application.other", "a = other\n");

    let (value, paths) = merged(Files::new(dir.path(), "application").formats::<Other>());

    assert_eq!(value, table(&[("a", "other")]));
    assert_eq!(paths, [other], "only the narrowed extension is a candidate");
}

#[test]
fn formats_reach_past_the_runs_set() {
    let dir = TempDir::new().expect("create a temp dir");
    let lines = write(dir.path(), "application.lines", "a = lines\n");

    let run = run::<Other, _>(
        Files::new(dir.path(), "application").formats::<Lines>(),
        Phase::Load,
        &ResolverChain::empty(),
        None,
    )
    .expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "lines")]));
    assert_eq!(run.origins[0].path(), Some(lines.as_path()));
}

#[test]
fn format_overrides_an_exact_files_extension() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "app.conf", "a = root\n");

    let (value, paths) = merged(Files::exact(&root).format(Lines));
    let unformatted = load(Files::exact(&root))
        .err()
        .expect("no format claims .conf");

    assert_eq!(value, table(&[("a", "root")]));
    assert_eq!(paths, [root]);
    assert!(
        matches!(
            unformatted.kind(),
            ConfigErrorKind::UnsupportedFormat { .. }
        ),
        "{unformatted:?}"
    );
}
