//! Environment variables as a configuration layer.

mod layer;

use std::borrow::Cow;
use std::ffi::OsString;
use std::fmt;
use std::sync::Arc;

use super::origin::Origin;
use super::source::Source;
use crate::ConfigValue;
use crate::managed::{ConfigError, ConfigErrorKind};

pub use layer::EnvError;

/// The separator that nests a variable's name into a path unless [`Env::separator`] picks
/// another.
const NESTING: &str = "__";

/// The environment variables whose names start with a prefix, as one layer.
///
/// [`Env::prefixed`] reads the process environment each time the plan runs, so every reload
/// sees the variables as they are then. [`Env::from_vars`] reads a fixed list instead, for
/// tests and embedding.
///
/// # Names
///
/// A variable belongs to the layer when its name starts with the prefix. The match is
/// case-sensitive: `APP_` does not take `app_port`. The rest of the name is split on the
/// separator (`__` by default) and each segment is lowercased, so a single `_` stays inside a
/// key:
///
/// | Variable | Path |
/// |---|---|
/// | `APP_SERVER__PORT` | `server.port` |
/// | `APP_LOG_LEVEL` | `log_level` |
/// | `APP_DB__POOL__MAX_SIZE` | `db.pool.max_size` |
///
/// Names that differ only in case after lowercasing (`APP_PORT` and `APP_port`) set the same
/// key. The variables are taken in order of their original names, by byte, and a later one
/// wins, so `APP_port` wins over `APP_PORT` whatever order the environment lists them in.
///
/// # Values
///
/// Each value is a literal string: `${...}` in it is text, never a placeholder. Binding
/// coerces strings, so `APP_SERVER__PORT=8080` binds into a `u16` and `APP_DEBUG=true` into a
/// `bool`. The layer sets no arrays and has no index syntax; arrays come from files.
///
/// # Errors
///
/// Reading fails with [`ConfigErrorKind::Source`], whose cause is an [`EnvError`] naming the
/// variables involved and never a value:
///
/// - an empty path segment, as in `APP___PORT`, `APP_PORT__` or the bare prefix `APP_`;
/// - one variable setting a value where another nests a table, as `APP_SERVER=x` does under
///   `APP_SERVER__PORT=1`.
///
/// A variable with the prefix whose name or value is not UTF-8 is skipped, with a `debug!`
/// event naming the variable, never its value.
///
/// The layer has no watch hints: a watcher cannot see the environment change.
///
/// ```
/// use aquifer::ConfigManager;
/// use aquifer::sources::Env;
///
/// let env = Env::from_vars("APP_", [("APP_SERVER__PORT", "8080"), ("HOME", "/root")]);
/// let manager = ConfigManager::builder().source(env).load()?;
///
/// assert_eq!(manager.get::<u16>("server.port")?, 8080);
/// assert!(!manager.contains("home"));
/// # Ok::<(), aquifer::ConfigError>(())
/// ```
#[derive(Clone)]
pub struct Env {
    origin: Origin,
    separator: Cow<'static, str>,
    vars: Vars,
}

/// Where an [`Env`] reads its variables from.
#[derive(Clone)]
enum Vars {
    /// The process environment, at each read.
    Process,
    /// A fixed list, in the order given.
    Given(Arc<[(OsString, OsString)]>),
}

impl Env {
    /// The process environment's variables whose names start with `prefix`, read each time the
    /// plan runs. An empty prefix takes every variable.
    ///
    /// ```
    /// use aquifer::sources::{Env, Origin, Source};
    ///
    /// let env = Env::prefixed("APP_");
    ///
    /// assert_eq!(env.origin(), &Origin::Env { prefix: "APP_".into() });
    /// ```
    pub fn prefixed(prefix: impl Into<Cow<'static, str>>) -> Self {
        Self::of(prefix.into(), Vars::Process)
    }

    /// The variables of `vars` whose names start with `prefix`, instead of the process
    /// environment. Of two entries with the same name, the later one wins.
    ///
    /// ```
    /// use aquifer::ConfigValue;
    /// use aquifer::sources::{Env, Source};
    ///
    /// let env = Env::from_vars("APP_", [("APP_LOG_LEVEL", "debug")]);
    /// let layer = env.read()?.expect("an environment layer is always present");
    ///
    /// assert!(matches!(layer.get_path("log_level"), Some(ConfigValue::Str(_))));
    /// # Ok::<(), aquifer::ConfigError>(())
    /// ```
    pub fn from_vars<K, V>(
        prefix: impl Into<Cow<'static, str>>,
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> Self
    where
        K: Into<OsString>,
        V: Into<OsString>,
    {
        let vars = vars
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect();

        Self::of(prefix.into(), Vars::Given(vars))
    }

    /// Nests on `separator` instead of `__`. An empty separator nests nothing: every variable
    /// is one top-level key.
    ///
    /// ```
    /// use aquifer::ConfigManager;
    /// use aquifer::sources::Env;
    ///
    /// let env = Env::from_vars("APP_", [("APP_SERVER.PORT", "8080")]).separator(".");
    /// let manager = ConfigManager::builder().source(env).load()?;
    ///
    /// assert_eq!(manager.get::<u16>("server.port")?, 8080);
    /// # Ok::<(), aquifer::ConfigError>(())
    /// ```
    #[must_use]
    pub fn separator(self, separator: impl Into<Cow<'static, str>>) -> Self {
        Self {
            separator: separator.into(),
            ..self
        }
    }

    fn of(prefix: Cow<'static, str>, vars: Vars) -> Self {
        Self {
            origin: Origin::Env { prefix },
            separator: Cow::Borrowed(NESTING),
            vars,
        }
    }

    fn prefix(&self) -> &str {
        match &self.origin {
            Origin::Env { prefix } => prefix,
            _ => unreachable!("an environment layer's origin is its prefix"),
        }
    }
}

impl fmt::Debug for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let vars = match &self.vars {
            Vars::Process => "process",
            Vars::Given(_) => "given",
        };

        f.debug_struct("Env")
            .field("origin", &self.origin)
            .field("separator", &self.separator)
            .field("vars", &vars)
            .finish()
    }
}

impl Source for Env {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    /// The variables as one tree; never absent, since no variable is an empty layer.
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        let layer = match &self.vars {
            Vars::Process => layer::build(self.prefix(), &self.separator, std::env::vars_os()),
            Vars::Given(vars) => layer::build(self.prefix(), &self.separator, vars.iter().cloned()),
        };

        layer.map(Some).map_err(|error| {
            ConfigErrorKind::Source {
                origin: self.origin.clone(),
                source: Box::new(error),
            }
            .into()
        })
    }
}

#[cfg(test)]
mod tests;
