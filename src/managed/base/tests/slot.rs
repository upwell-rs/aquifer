//! The base slot: the source engine's first layer in every load and reload, under every plan
//! and source and over the field defaults.

use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use super::*;
use crate::managed::ConfigManager;
use crate::sources::tests::write;
use crate::sources::{Flow, Memory, Plan, Requests, Round};
use crate::{Reloader, StaticValue};

static BASE_TREE: StaticValue = StaticValue::Table(&[
    ("a", StaticValue::Str("1")),
    ("b", StaticValue::Str("1")),
    (
        "server",
        StaticValue::Table(&[("host", StaticValue::Str("localhost"))]),
    ),
]);

static BASE: Defaults = Defaults::from_static("defaults.toml", &BASE_TREE);

static OTHER_TREE: StaticValue = StaticValue::Table(&[("c", StaticValue::Str("3"))]);

static OTHER: Defaults = Defaults::from_static("other.toml", &OTHER_TREE);

fn base_origin() -> Origin {
    Origin::Memory("defaults.toml".into())
}

#[test]
fn base_alone_loads() {
    let manager = ConfigManager::builder()
        .defaults(&BASE)
        .load()
        .expect("a base alone loads");

    assert_eq!(manager.get::<String>("a").expect("a is set"), "1");
    assert_eq!(
        manager
            .get::<String>("server.host")
            .expect("server.host is set"),
        "localhost"
    );
    assert!(manager.contains("server.host"));
    assert_eq!(manager.sources(), [base_origin()]);
    assert!(manager.watch_hints().is_empty(), "a base is not watched");
}

#[test]
fn sources_override_base() {
    let source = Memory::new(Lines, "a = 2\n");

    let before = ConfigManager::builder()
        .defaults(&BASE)
        .source(source.clone())
        .load()
        .expect("the load succeeds");
    let after = ConfigManager::builder()
        .source(source)
        .defaults(&BASE)
        .load()
        .expect("the load succeeds");

    for manager in [before, after] {
        assert_eq!(manager.get::<String>("a").expect("a is set"), "2");
        assert_eq!(manager.get::<String>("b").expect("b is set"), "1");
        assert_eq!(
            manager.sources(),
            [base_origin(), Origin::Memory("<in-memory>".into())],
            "the base is first whatever the call order"
        );
    }
}

#[cfg(feature = "serde")]
mod field_defaults {
    use super::*;
    use crate::Config;

    /// A pool whose size has a field default.
    #[derive(Debug, serde::Deserialize, Config)]
    struct Pool {
        #[config(default = "1")]
        size: u16,
    }

    static POOLS_TREE: StaticValue = StaticValue::Table(&[(
        "db",
        StaticValue::Table(&[
            (
                "primary",
                StaticValue::Table(&[("size", StaticValue::Int(5))]),
            ),
            (
                "replica",
                StaticValue::Table(&[("size", StaticValue::Int(7))]),
            ),
        ]),
    )]);

    static POOLS: Defaults = Defaults::from_static("defaults.toml", &POOLS_TREE);

    #[test]
    fn base_beats_field_defaults() {
        let manager = ConfigManager::builder()
            .defaults(&POOLS)
            .load()
            .expect("the load succeeds")
            .with_config::<Pool>("db.primary")
            .with_config::<Pool>("db.replica")
            .with_config::<Pool>("db.spare");

        let size = |path: &str| manager.get_config::<Pool>(path).expect("a pool").size;

        assert_eq!(size("db.primary"), 5);
        assert_eq!(size("db.replica"), 7);
        assert_eq!(
            size("db.spare"),
            1,
            "a field default fills what the base leaves out"
        );
    }
}

/// A plan that requests nothing and records what its first round saw merged at `server.host`.
#[derive(Clone)]
struct Peek(Arc<Mutex<Option<ConfigValue>>>);

impl Plan<(Lines,)> for Peek {
    fn round(
        &mut self,
        round: &Round<'_, (Lines,)>,
        _requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.index() == 0 {
            *self.0.lock().expect("peek lock") = round.merged().get_path("server.host").cloned();
        }

        Ok(Flow::Done)
    }
}

#[test]
fn plans_see_base() {
    let seen = Arc::new(Mutex::new(None));

    ConfigManager::builder()
        .formats::<(Lines,)>()
        .defaults(&BASE)
        .plan(Peek(Arc::clone(&seen)))
        .load()
        .expect("the load succeeds");

    assert_eq!(
        *seen.lock().expect("peek lock"),
        Some(ConfigValue::parsed_str("localhost").expect("a plain string")),
        "a plan's first round sees the base"
    );
}

#[test]
fn reload_restores_base_value() {
    let dir = TempDir::new().expect("create a temp dir");
    let file = write(dir.path(), "app.lines", "a = 2\n");
    let manager = ConfigManager::builder()
        .formats::<(Lines,)>()
        .defaults(&BASE)
        .file(&file)
        .load()
        .expect("the load succeeds");
    let reloader = Reloader::new(manager);

    assert_eq!(reloader.get::<String>("a").expect("a is set"), "2");

    write(dir.path(), "app.lines", "other = x\n");
    reloader.reload().expect("the reload succeeds");

    assert_eq!(
        reloader
            .get::<String>("a")
            .expect("a falls back to the base"),
        "1"
    );
    assert_eq!(reloader.get::<String>("other").expect("other is set"), "x");
    assert_eq!(reloader.sources(), [base_origin(), Origin::File(file)]);
}

#[test]
fn second_defaults_call_replaces() {
    let manager = ConfigManager::builder()
        .defaults(&BASE)
        .defaults(&OTHER)
        .load()
        .expect("the load succeeds");

    assert!(!manager.contains("a"), "the first base is gone");
    assert_eq!(manager.get::<String>("c").expect("c is set"), "3");
    assert_eq!(manager.sources(), [Origin::Memory("other.toml".into())]);
}

#[test]
fn a_parsed_base_loads_like_a_static_one() {
    let parsed = Defaults::parse::<Lines>("defaults.lines", "a = 1\n").expect("it parses");

    let manager = ConfigManager::builder()
        .defaults(parsed)
        .load()
        .expect("the load succeeds");

    assert_eq!(manager.get::<String>("a").expect("a is set"), "1");
    assert_eq!(manager.sources(), [Origin::Memory("defaults.lines".into())]);
}

#[cfg(all(feature = "write", feature = "toml"))]
#[test]
fn base_is_not_written() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("config.toml");
    let manager = ConfigManager::builder()
        .formats::<crate::Toml>()
        .defaults(&BASE)
        .plan(crate::Files::new(dir.path(), "config").writable())
        .load()
        .expect("the load succeeds");
    let reloader = Reloader::new(manager);

    let targets: Vec<_> = reloader
        .write_targets()
        .iter()
        .map(|target| target.path.clone())
        .collect();

    assert_eq!(
        targets,
        std::slice::from_ref(&path),
        "the base is no write target"
    );

    reloader
        .edit_file(|file| {
            file.set("mode", "dark")?;
            Ok::<_, crate::WriteError>(())
        })
        .expect("the edit succeeds");

    assert_eq!(
        std::fs::read_to_string(&path).expect("the file is written"),
        "mode = \"dark\"\n",
        "an edit writes the file's own tree, not the base"
    );
    assert_eq!(reloader.get::<String>("a").expect("the base stays"), "1");
}

#[test]
fn no_base_unchanged() {
    let dir = TempDir::new().expect("create a temp dir");
    let file = write(dir.path(), "app.lines", "a = 2\n");
    let manager = ConfigManager::builder()
        .formats::<(Lines,)>()
        .file(&file)
        .source(Memory::new(Lines, "b = 3\n"))
        .load()
        .expect("the load succeeds");

    let reread = manager
        .reread(&crate::ConfigOverlay::default())
        .expect("the reread succeeds");

    assert_eq!(manager.root(), &table(&[("a", "2"), ("b", "3")]));
    assert_eq!(
        manager.sources(),
        [
            Origin::File(file.clone()),
            Origin::Memory("<in-memory>".into())
        ]
    );
    assert_eq!(&reread.root, manager.root());
    assert_eq!(reread.sources, manager.sources());
    assert!(manager.base_tree().is_none());
}
