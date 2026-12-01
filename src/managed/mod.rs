//! Loading and merging configuration files.
//!
//! A [`ConfigManager`] runs a plan that reads config sources, deep-merges them into one tree,
//! and deserializes typed values from property paths. The same type may be read at several
//! paths: `app.db.reader` and `app.db.writer` can both hold a `DbConfig`.

mod builder;
mod declared;
mod dirs;
mod discovery;
mod include;
mod overlay;
mod selection;
mod snapshot;
mod source;

use std::any::TypeId;
use std::path::PathBuf;

use serde::de::DeserializeOwned;

pub use builder::ConfigManagerBuilder;
pub use declared::ConfigPath;
pub use dirs::DirectoriesResolver;
pub(crate) use discovery::Discovered;
pub use include::IncludeError;
pub use overlay::{ConfigOverlay, ConfigOverlayError};
pub use selection::SelectionError;
pub(crate) use snapshot::{ConfigSnapshot, config_with_snapshot, snapshot_matches};

use crate::DefaultSpec;
use crate::sources::Origin;

/// Runtime, object-safe access to a config type's [`DefaultSpec`].
///
/// [`ConfigProperties`] exposes its defaults as the associated `const`
/// [`DEFAULTS`](ConfigProperties::DEFAULTS), which is unreachable through a trait object (a
/// `const` is not part of the vtable). This companion trait — blanket-implemented for every
/// `ConfigProperties` — re-exposes that const through a `&self` method, so the spec can be
/// read from a value or a `dyn ConfigDefaults`.
pub trait ConfigDefaults {
    /// This type's field defaults (its [`ConfigProperties::DEFAULTS`]).
    fn defaults(&self) -> DefaultSpec;
}

impl<T: ConfigProperties> ConfigDefaults for T {
    fn defaults(&self) -> DefaultSpec {
        T::DEFAULTS
    }
}
pub use source::ConfigManager;
pub(crate) use source::merge_into;

/// Errors from loading, merging, and binding configuration.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigError {
    #[error("failed to read config file '{}': {source}", .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A source's text is not valid in its format. An in-memory document reports its label.
    #[error("failed to parse config source '{origin}': {source}")]
    Parse {
        origin: Origin,
        #[source]
        source: crate::TemplateError,
    },

    /// An exact file whose extension no format claims.
    #[error("unsupported config file format for '{}'", .path.display())]
    UnsupportedFormat { path: PathBuf },

    /// A required source is absent, such as an exact file that does not exist.
    #[error("required config source '{origin}' is absent")]
    MissingSource { origin: Origin },

    /// A custom source failed to read. Like a [`ProviderError`](crate::ProviderError) cause,
    /// `source` must not carry a value it read.
    #[error("failed to read config source '{origin}': {source}")]
    Source {
        origin: Origin,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync + 'static>,
    },

    /// A plan still wanted another round after `limit` rounds.
    #[error("config plan did not finish within {limit} rounds")]
    RoundLimit { limit: usize },

    /// A profile or environment selection is invalid. `key` names the selector (`<given>` for
    /// names the caller gave), never a selected name, since names may come from the
    /// environment.
    #[error("invalid selection from '{key}': {reason}")]
    InvalidSelection { key: String, reason: SelectionError },

    /// A file's includes cannot be loaded. `origin` is the including file.
    #[error("'{origin}' {reason}")]
    Include {
        origin: Origin,
        reason: IncludeError,
    },

    /// A plan layered a probe from another run.
    #[error("config plan layered a probe it did not read in this run")]
    UnknownProbe,

    #[error("no configuration found at path '{path}'")]
    MissingPath { path: String },

    #[error("config substitution failed at '{path}': {source}")]
    Substitution {
        path: String,
        #[source]
        source: crate::TemplateError,
    },

    /// A resolver failed while answering a load-time key, such as a profile selector.
    /// The key names the lookup, never a resolved value.
    #[error("resolver failed for '{key}': {source}")]
    Provider {
        key: String,
        #[source]
        source: crate::ProviderError,
    },
}

/// A struct readable from a configuration subtree, with compile-time defaults and schema.
///
/// Implemented by hand or by a derive. The type must also be `Deserialize`.
pub trait ConfigProperties: DeserializeOwned + Send + Sync + 'static + Sized {
    /// A display name for the type, used in reports and error messages.
    const NAME: &'static str;

    /// The type's field defaults: template strings merged *under* the config so they
    /// resolve through the normal `${...}` pipeline (see
    /// [`ConfigManager::get_config`](crate::ConfigManager::get_config)).
    ///
    /// Defaults to [`DefaultSpec::None`](crate::DefaultSpec::None): no field carries a
    /// default. For runtime access through a value or trait object, use
    /// [`ConfigDefaults::defaults`].
    const DEFAULTS: DefaultSpec = DefaultSpec::none();

    /// The type's declared fields, docs, and declaration.
    ///
    /// Defaults to [`ConfigSchema::UNDECLARED`](crate::schema::ConfigSchema::UNDECLARED), in which
    /// case tooling traces the type's `Deserialize` impl for its shape instead.
    const SCHEMA: crate::schema::ConfigSchema = crate::schema::ConfigSchema::UNDECLARED;
}

/// A config type registered at a property path, so the manager seeds its defaults into the
/// tree (which lets one path's default reference another as `${a.b.c}`) and tooling can
/// describe it.
#[derive(Clone)]
pub struct ConfigBinding {
    /// The bound type's [`NAME`](ConfigProperties::NAME).
    pub type_name: &'static str,
    /// The bound type, to recognise a repeated registration.
    pub type_id: TypeId,
    /// The property path the type is bound at.
    pub path: String,
    /// The type's compile-time defaults.
    pub defaults: DefaultSpec,
    /// The bound type's value shape, for tooling.
    pub describe: fn() -> crate::schema::ValueSchema,
}

impl ConfigBinding {
    /// Builds a binding for type `T` at `path`.
    pub fn of<T: ConfigProperties>(path: impl Into<String>) -> Self {
        Self {
            type_name: T::NAME,
            type_id: TypeId::of::<T>(),
            path: path.into(),
            defaults: T::DEFAULTS,
            describe: crate::schema::config_value_schema::<T>,
        }
    }
}

impl std::fmt::Debug for ConfigBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigBinding")
            .field("type_name", &self.type_name)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}
