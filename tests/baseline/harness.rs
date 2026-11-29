//! The only module that names the current loading and reload API.
//!
//! Every table in this suite goes through these functions, so when the API is redesigned
//! (aquifer#3, #14) the harness is rewritten and the tables stay as the regression baseline.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

#[cfg(feature = "yaml")]
use aquifer::Dynamic;
use aquifer::{
    Cfg, ConfigError, ConfigManager, ConfigProperties, ConfigReloadError, ConfigReloader,
    ConfigStore, MapResolver, ResolverChain, Toml,
};
use serde::Deserialize;
use tempfile::TempDir;

/// A format-agnostic merged tree. Table order is not part of the contract.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Tree {
    Bool(bool),
    Int(i64),
    Str(String),
    List(Vec<Tree>),
    Table(BTreeMap<String, Tree>),
}

impl Tree {
    /// The child at `key` of a table.
    pub fn at(&self, key: &str) -> Tree {
        let Tree::Table(entries) = self else {
            panic!("expected a table holding `{key}`, found {self:?}");
        };

        entries
            .get(key)
            .cloned()
            .unwrap_or_else(|| panic!("expected `{key}` in {self:?}"))
    }
}

impl ConfigProperties for Tree {
    const NAME: &'static str = "Tree";
}

/// Why a load or reload failed, independent of the error type that reports it (aquifer#10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Io,
    Parse,
    UnsupportedFormat,
    Other,
}

/// An integer leaf.
pub fn int(value: i64) -> Tree {
    Tree::Int(value)
}

/// A string leaf.
pub fn text(value: &str) -> Tree {
    Tree::Str(value.to_string())
}

/// A list of leaves.
pub fn list(items: &[Tree]) -> Tree {
    Tree::List(items.to_vec())
}

/// A table from `(key, value)` pairs.
pub fn table(entries: &[(&str, Tree)]) -> Tree {
    Tree::Table(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect(),
    )
}

/// The empty root table.
pub fn empty() -> Tree {
    table(&[])
}

/// A temporary config directory owned by one test.
pub struct Fixture {
    dir: TempDir,
}

impl Fixture {
    /// Creates an empty config directory.
    pub fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("aquifer-baseline-")
            .tempdir()
            .expect("create a temp config dir");

        Self { dir }
    }

    /// Creates a directory holding `files`, given as `(name, contents)`.
    pub fn with(files: &[(&str, &str)]) -> Self {
        let fixture = Self::new();

        for (name, contents) in files {
            fixture.write(name, contents);
        }

        fixture
    }

    /// Writes (or overwrites) one file.
    pub fn write(&self, name: &str, contents: &str) {
        fs::write(self.dir.path().join(name), contents).expect("write a fixture file");
    }

    /// Deletes one file.
    pub fn remove(&self, name: &str) {
        fs::remove_file(self.dir.path().join(name)).expect("remove a fixture file");
    }

    /// The config directory.
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }
}

/// Which formats a directory load reads.
#[derive(Debug, Clone, Copy)]
pub enum Formats {
    /// `application*.toml` only.
    Toml,
    /// Every enabled format, by extension.
    #[cfg(feature = "yaml")]
    Dynamic,
}

/// Loads `application` plus `application-<profile>` from the fixture directory.
///
/// `env_profiles` stands in for `UPWELL_PROFILES` through an in-memory resolver, so the process
/// environment is never read.
pub fn load_dir(
    fixture: &Fixture,
    formats: Formats,
    env_profiles: Option<&str>,
    explicit: &[&str],
) -> Result<Tree, Failure> {
    let resolvers = profile_resolvers(env_profiles);
    let explicit = owned(explicit);
    let manager = match formats {
        Formats::Toml => {
            ConfigManager::<Toml>::load_in_with_resolvers(fixture.dir(), &explicit, resolvers)
                .map(ConfigManager::into_dynamic)
        }
        #[cfg(feature = "yaml")]
        Formats::Dynamic => {
            ConfigManager::<Dynamic>::load_in_with_resolvers(fixture.dir(), &explicit, resolvers)
        }
    }
    .map_err(failure)?;

    root(&manager)
}

/// Loads exactly `file` (required) plus its `<stem>-<profile>.<ext>` siblings.
pub fn load_exact(fixture: &Fixture, file: &str, explicit: &[&str]) -> Result<Tree, Failure> {
    let manager = ConfigManager::<Toml>::load_file(&fixture.dir().join(file), &owned(explicit))
        .map_err(failure)?;

    root(&manager)
}

/// A live reloader over a TOML directory load, bound at `app`.
pub struct Reload {
    reloader: ConfigReloader,
    store: ConfigStore,
}

impl Reload {
    /// Loads the fixture directory with `explicit` profiles and binds `app`.
    pub fn open(fixture: &Fixture, explicit: &[&str]) -> Self {
        let manager = ConfigManager::<Toml>::load_in_with_resolvers(
            fixture.dir(),
            &owned(explicit),
            ResolverChain::empty(),
        )
        .expect("initial load")
        .with_config::<Tree>("app")
        .into_dynamic();
        let (store, slots) = ConfigStore::build(&manager).expect("bind app");

        Self {
            reloader: ConfigReloader::new(manager, slots),
            store,
        }
    }

    /// Re-reads the sources and returns the staged `app` value, or `None` when nothing
    /// changed. Nothing is committed.
    pub fn stage(&self) -> Result<Option<Tree>, Failure> {
        let staged = self.reloader.stage().map_err(reload_failure)?;

        if staged.is_empty() {
            return Ok(None);
        }

        let candidate = staged
            .candidate_store()
            .resolve_path::<Cfg<Tree>>("app")
            .expect("the candidate store binds app");
        let value = Tree::clone(&candidate.get());

        Ok(Some(value))
    }

    /// Re-reads the sources and commits whatever changed.
    pub fn commit(&self) -> Result<(), Failure> {
        let staged = self.reloader.stage().map_err(reload_failure)?;

        staged.commit();

        Ok(())
    }

    /// The live `app` value.
    pub fn live(&self) -> Tree {
        let cfg = self
            .store
            .resolve_path::<Cfg<Tree>>("app")
            .expect("the store binds app");

        Tree::clone(&cfg.get())
    }
}

fn root<F>(manager: &ConfigManager<F>) -> Result<Tree, Failure> {
    manager.get::<Tree>("").map_err(failure)
}

fn profile_resolvers(env_profiles: Option<&str>) -> ResolverChain {
    let Some(value) = env_profiles else {
        return ResolverChain::empty();
    };
    let resolver = MapResolver(HashMap::from([(
        "UPWELL_PROFILES".to_string(),
        value.to_string(),
    )]));

    ResolverChain(vec![Box::new(resolver)])
}

fn owned(profiles: &[&str]) -> Vec<String> {
    profiles
        .iter()
        .map(|profile| (*profile).to_string())
        .collect()
}

fn failure(error: ConfigError) -> Failure {
    match error {
        ConfigError::Io { .. } => Failure::Io,
        ConfigError::Parse { .. } => Failure::Parse,
        ConfigError::UnsupportedFormat { .. } => Failure::UnsupportedFormat,
        _ => Failure::Other,
    }
}

fn reload_failure(error: ConfigReloadError) -> Failure {
    match error {
        ConfigReloadError::Load(error) => failure(error),
        _ => Failure::Other,
    }
}
