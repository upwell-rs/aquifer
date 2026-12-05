//! The builder: plan order, formats, resolvers, and what a reload runs again.

use std::collections::HashMap;

use tempfile::TempDir;

use crate::managed::{ConfigErrorKind, ConfigManager, ConfigOverlay};
use crate::sources::tests::{Lines, table, write};
use crate::sources::{Files, Memory, Origin, Single};
use crate::{MapResolver, ResolverChain, WatchHint};

fn resolver(key: &str, value: &str) -> MapResolver {
    MapResolver(HashMap::from([(key.to_string(), value.to_string())]))
}

#[test]
fn plans_layer_in_builder_order_so_the_last_wins() {
    let dir = TempDir::new().expect("create a temp dir");
    let file = write(dir.path(), "app.lines", "name = file\nport = 1\n");

    let manager = ConfigManager::builder()
        .formats::<(Lines,)>()
        .plan(Files::exact(&file))
        .source(Memory::new(Lines, "name = memory\n"))
        .load()
        .expect("the load succeeds");

    assert_eq!(manager.root(), &table(&[("name", "memory"), ("port", "1")]));
    assert_eq!(
        manager.sources(),
        [
            Origin::File(file.clone()),
            Origin::Memory("<in-memory>".into())
        ],
        "sources lists every layer's origin"
    );
    assert_eq!(
        manager.watch_hints(),
        [WatchHint::File(file)],
        "a document is not watched"
    );
}

#[test]
fn formats_choose_what_plans_search() {
    let dir = TempDir::new().expect("create a temp dir");
    let lines = write(dir.path(), "application.lines", "a = lines\n");
    write(dir.path(), "application.toml", "a = \"toml\"\n");

    let manager: ConfigManager<(Lines,)> = ConfigManager::builder()
        .formats::<(Lines,)>()
        .plan(Files::new(dir.path(), "application"))
        .load()
        .expect("the directory loads");

    assert_eq!(manager.root(), &table(&[("a", "lines")]));
    assert_eq!(manager.sources(), [Origin::File(lines.clone())]);
    assert_eq!(manager.watch_hints(), [WatchHint::File(lines)]);
}

#[test]
fn load_runs_one_plan() {
    let manager = ConfigManager::load(Single(Memory::new(Lines, "mode = fast\n")))
        .expect("the load succeeds");

    assert_eq!(manager.root(), &table(&[("mode", "fast")]));
}

#[test]
fn resolvers_serve_the_load_and_the_reads_after_it() {
    let manager = ConfigManager::builder()
        .resolvers(ResolverChain(vec![Box::new(resolver("HOST", "example"))]))
        .resolver(Box::new(resolver("PORT", "8080")))
        .source(Memory::new(Lines, "host = ${HOST}\nport = ${PORT}\n"))
        .load()
        .expect("the load succeeds");

    assert_eq!(manager.get::<String>("host").expect("host"), "example");
    assert_eq!(manager.get::<u16>("port").expect("port"), 8080);
}

#[test]
fn a_reload_runs_the_stored_plan_again() {
    let dir = TempDir::new().expect("create a temp dir");

    let manager = ConfigManager::builder()
        .formats::<(Lines,)>()
        .plan(Files::new(dir.path(), "application"))
        .load()
        .expect("an empty directory loads");
    let created = write(dir.path(), "application.lines", "a = 1\n");
    let reread = manager
        .reread(&ConfigOverlay::default())
        .expect("the reread succeeds");

    assert!(manager.sources().is_empty());
    assert_eq!(
        manager.watch_hints(),
        [WatchHint::File(created.clone())],
        "the absent candidate is watched"
    );
    assert_eq!(reread.root, table(&[("a", "1")]));
    assert_eq!(
        reread.sources,
        [Origin::File(created)],
        "the reload searches again"
    );
}

#[test]
fn a_failing_plan_fails_the_load() {
    let dir = TempDir::new().expect("create a temp dir");
    let missing = dir.path().join("gone.lines");

    let error = ConfigManager::builder()
        .formats::<(Lines,)>()
        .plan(Files::exact(&missing))
        .load()
        .err()
        .expect("a missing exact file fails");

    assert!(
        matches!(error.kind(), ConfigErrorKind::MissingSource { origin } if *origin == Origin::File(missing)),
        "{error:?}"
    );
}

#[test]
fn file_reads_one_required_file_parsed_by_extension() {
    let dir = TempDir::new().expect("create a temp dir");
    let file = write(dir.path(), "app.lines", "a = 1\n");
    let missing = dir.path().join("gone.lines");
    let unclaimed = write(dir.path(), "app.conf", "a = 1\n");

    let manager = ConfigManager::builder()
        .formats::<(Lines,)>()
        .file(&file)
        .load()
        .expect("the file loads");
    let absent = ConfigManager::builder()
        .formats::<(Lines,)>()
        .file(&missing)
        .load()
        .err()
        .expect("a missing file fails");
    let unsupported = ConfigManager::builder()
        .formats::<(Lines,)>()
        .file(&unclaimed)
        .load()
        .err()
        .expect("an extension no format claims fails");

    assert_eq!(manager.root(), &table(&[("a", "1")]));
    assert_eq!(manager.sources(), [Origin::File(file)]);
    assert!(
        matches!(absent.kind(), ConfigErrorKind::MissingSource { origin } if *origin == Origin::File(missing)),
        "{absent:?}"
    );
    assert!(
        matches!(unsupported.kind(), ConfigErrorKind::UnsupportedFormat { path } if *path == unclaimed),
        "{unsupported:?}"
    );
}

/// The process environment's `CARGO_PKG_NAME`, which the test runner sets: the variable the
/// `.env` tests read without changing the environment.
fn package_name() -> &'static str {
    let expected = env!("CARGO_PKG_NAME");

    assert_eq!(
        std::env::var("CARGO_PKG_NAME").as_deref(),
        Ok(expected),
        "the test runner sets the package's variables"
    );

    expected
}

#[test]
fn env_wins_over_an_earlier_file_or_plan() {
    let dir = TempDir::new().expect("create a temp dir");
    let file = write(dir.path(), "application.lines", "name = file\nport = 1\n");
    let name = package_name();

    let over_file = ConfigManager::builder()
        .formats::<(Lines,)>()
        .file(&file)
        .env("CARGO_PKG_")
        .load()
        .expect("the layers load");
    let over_plan = ConfigManager::builder()
        .formats::<(Lines,)>()
        .plan(Files::new(dir.path(), "application"))
        .env("CARGO_PKG_")
        .load()
        .expect("the layers load");

    for manager in [over_file, over_plan] {
        assert_eq!(manager.get::<String>("name").expect("name"), name);
        assert_eq!(manager.get::<u16>("port").expect("port"), 1);
        assert_eq!(
            manager.sources(),
            [
                Origin::File(file.clone()),
                Origin::Env {
                    prefix: "CARGO_PKG_".into()
                }
            ]
        );
        assert_eq!(
            manager.watch_hints(),
            [WatchHint::File(file.clone())],
            "the environment is not watched"
        );
    }
}

#[test]
fn a_file_after_env_wins_over_it() {
    let dir = TempDir::new().expect("create a temp dir");
    let file = write(dir.path(), "application.lines", "name = file\n");

    package_name();

    let manager = ConfigManager::builder()
        .formats::<(Lines,)>()
        .env("CARGO_PKG_")
        .file(&file)
        .load()
        .expect("the layers load");

    assert_eq!(manager.get::<String>("name").expect("name"), "file");
}
