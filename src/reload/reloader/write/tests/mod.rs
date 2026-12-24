//! The reloader's write-back: its write targets, and the edits that write them.

#[cfg(feature = "toml")]
mod edit;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod empty;
#[cfg(feature = "json")]
mod floats;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod formats;
#[cfg(all(feature = "json", feature = "json5"))]
mod lenient;
#[cfg(feature = "yaml")]
mod remove;
#[cfg(feature = "toml")]
mod section;
mod targets;
mod verify;

use std::path::Path;
#[cfg(feature = "toml")]
use std::path::PathBuf;

#[cfg(feature = "toml")]
use tempfile::TempDir;

use crate::format::{ConfigFormats, EditSet};
#[cfg(feature = "toml")]
use crate::sources::Env;
use crate::sources::Source;
use crate::{ConfigManager, Reloader};
#[cfg(feature = "toml")]
use crate::{Files, Toml};

/// A reloader of the set `S` over the one `source`.
fn reloader<S: EditSet + ConfigFormats>(source: impl Source + Clone) -> Reloader<S> {
    let manager = ConfigManager::builder()
        .formats::<S>()
        .source(source)
        .load()
        .expect("the load succeeds");

    Reloader::new(manager)
}

/// The text of the file at `path`.
fn text(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read the file")
}

/// A config directory whose writable `config.toml` a TOML reloader reads, under the
/// environment layer `vars` (prefix `APP_`).
#[cfg(feature = "toml")]
struct Fixture {
    dir: TempDir,
    reloader: Reloader<Toml>,
}

#[cfg(feature = "toml")]
impl Fixture {
    /// `config.toml` holding `text`, or absent with `None`.
    fn new(text: Option<&str>) -> Self {
        Self::with_env(text, &[])
    }

    fn with_env(text: Option<&str>, vars: &[(&str, &str)]) -> Self {
        Self::with_manager(text, vars, |manager| manager)
    }

    /// Like [`with_env`](Self::with_env), with the loaded manager passed through `configure`.
    fn with_manager(
        text: Option<&str>,
        vars: &[(&str, &str)],
        configure: impl FnOnce(ConfigManager<Toml>) -> ConfigManager<Toml>,
    ) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("aquifer-write-")
            .tempdir()
            .expect("create a temp config dir");

        if let Some(text) = text {
            std::fs::write(dir.path().join("config.toml"), text).expect("write the config");
        }

        let manager = ConfigManager::builder()
            .formats::<Toml>()
            .plan(Files::new(dir.path(), "config").writable())
            .source(Env::from_vars("APP_", vars.iter().copied()))
            .load()
            .expect("the load succeeds");

        Self {
            dir,
            reloader: Reloader::new(configure(manager)),
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("config.toml")
    }

    /// The file's text, `None` when it is absent.
    fn text(&self) -> Option<String> {
        std::fs::read_to_string(self.path()).ok()
    }
}
