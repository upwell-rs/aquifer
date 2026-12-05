//! The only module that names the current loading and reload API.
//!
//! Every table in this suite goes through these functions, so when the API is redesigned
//! (aquifer#3, #14) the harness is rewritten and the tables stay as the regression baseline.
//! Since aquifer#1 reloads go through the framework-free `Reloader`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use aquifer::{
    ConfigError, ConfigErrorKind, ConfigManager, FilePattern, Files, Live, MapResolver,
    ProfilePlan, ReloadError, Reloader, ResolverChain, Select, Selector, Toml,
};
use aquifer_macros::Config;
use serde::Deserialize;
use tempfile::TempDir;

/// A format-agnostic merged tree. Table order is not part of the contract.
#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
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
    let builder = ConfigManager::builder().resolvers(profile_resolvers(env_profiles));
    let plan = ambient(fixture, explicit);

    match formats {
        Formats::Toml => root(
            &builder
                .formats::<Toml>()
                .plan(plan)
                .load()
                .map_err(failure)?,
        ),
        #[cfg(feature = "yaml")]
        Formats::Dynamic => root(&builder.plan(plan).load().map_err(failure)?),
    }
}

/// Loads exactly `file` (required) plus its `<stem>-<profile>.<ext>` siblings.
pub fn load_exact(fixture: &Fixture, file: &str, explicit: &[&str]) -> Result<Tree, Failure> {
    let manager = ConfigManager::builder()
        .formats::<Toml>()
        .plan(exact(fixture, file, explicit))
        .load()
        .map_err(failure)?;

    root(&manager)
}

/// A live reloader over a TOML load, bound at `app`.
pub struct Reload {
    reloader: Reloader<Toml>,
    app: Live<Tree>,
}

impl Reload {
    /// Loads the fixture directory with `explicit` profiles and binds `app`.
    pub fn open(fixture: &Fixture, explicit: &[&str]) -> Self {
        let manager = ConfigManager::builder()
            .formats::<Toml>()
            .resolvers(ResolverChain::empty())
            .plan(ambient(fixture, explicit))
            .load()
            .expect("initial load");

        Self::over(manager)
    }

    /// Loads exactly `file` (required) plus its `<stem>-<profile>.<ext>` siblings and binds `app`.
    pub fn open_exact(fixture: &Fixture, file: &str, explicit: &[&str]) -> Self {
        let manager = ConfigManager::builder()
            .formats::<Toml>()
            .plan(exact(fixture, file, explicit))
            .load()
            .expect("initial load");

        Self::over(manager)
    }

    /// Parses `text` as an in-memory TOML document and binds `app`.
    pub fn in_memory(text: &str) -> Self {
        let manager = ConfigManager::<Toml>::from_str(text).expect("parse the document");

        Self::over(manager)
    }

    fn over(manager: ConfigManager<Toml>) -> Self {
        let reloader = Reloader::new(manager);
        let app = reloader.bind::<Tree>("app").expect("bind app");

        Self { reloader, app }
    }

    /// Re-reads the sources and returns the staged `app` value, or `None` when it did not
    /// change. Nothing is committed.
    pub fn stage(&self) -> Result<Option<Tree>, Failure> {
        let staged = self.reloader.stage().map_err(reload_failure)?;

        if staged.changed().is_empty() {
            return Ok(None);
        }

        let value = staged
            .value::<Tree>("app")
            .expect("the staged reload binds app");

        Ok(Some(Tree::clone(&value)))
    }

    /// Re-reads the sources and commits whatever changed.
    pub fn commit(&self) -> Result<(), Failure> {
        self.reloader.reload().map_err(reload_failure)?;

        Ok(())
    }

    /// The live `app` value.
    pub fn live(&self) -> Tree {
        Tree::clone(&self.app.get())
    }

    /// The file names the committed tree was read from, in merge order.
    pub fn sources(&self) -> Vec<String> {
        self.reloader
            .sources()
            .iter()
            .map(|origin| {
                origin
                    .path()
                    .and_then(|path| path.file_name())
                    .expect("a source is a file")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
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

/// `root` with the profiles `select` picks, each named `<base>-<profile>` beside it.
fn profiles(root: Files, select: Select) -> ProfilePlan {
    let pattern = FilePattern::new("{base}-{name}").expect("the profile pattern is valid");

    ProfilePlan::new(root, pattern).profiles(select)
}

/// `application` in the fixture with the profiles of `UPWELL_PROFILES`, then `explicit`.
fn ambient(fixture: &Fixture, explicit: &[&str]) -> ProfilePlan {
    let select = Select::all([
        Selector::Given(owned(explicit)),
        Selector::Env("UPWELL_PROFILES".into()),
    ]);

    profiles(Files::new(fixture.dir(), "application"), select)
}

/// Exactly `file` (required), then its `<stem>-<profile>.<ext>` siblings for `explicit`.
fn exact(fixture: &Fixture, file: &str, explicit: &[&str]) -> ProfilePlan {
    profiles(
        Files::exact(fixture.dir().join(file)),
        Select::given(owned(explicit)),
    )
}

fn failure(error: ConfigError) -> Failure {
    match error.kind() {
        ConfigErrorKind::Io { .. } | ConfigErrorKind::MissingSource { .. } => Failure::Io,
        ConfigErrorKind::Parse { .. } => Failure::Parse,
        ConfigErrorKind::UnsupportedFormat { .. } => Failure::UnsupportedFormat,
        _ => Failure::Other,
    }
}

fn reload_failure(error: ReloadError) -> Failure {
    match error {
        ReloadError::Load(error) => failure(error),
        _ => Failure::Other,
    }
}
