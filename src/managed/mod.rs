//! Loading and merging configuration files.
//!
//! A [`ConfigManager`] discovers `application[-<profile>].<ext>` files, deep-merges them into
//! one tree, and deserializes typed values from property paths. The same type may be read at
//! several paths: `app.db.reader` and `app.db.writer` can both hold a `DbConfig`.

mod declared;
mod dirs;
mod discovery;
mod overlay;
mod source;
mod trigger;

use std::any::TypeId;
use std::path::PathBuf;

use serde::de::DeserializeOwned;

pub use declared::ConfigPath;
pub use dirs::DirectoriesResolver;
pub(crate) use discovery::Discovered;
pub use overlay::{ConfigOverlay, ConfigOverlayError};
pub(crate) use source::ConfigSnapshot;
pub use trigger::{
    ReloadCause, ReloadSummary, ReloadTarget, spawn_reload_triggers, stop_reload_triggers,
};

use crate::DefaultSpec;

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
#[cfg(feature = "toml")]
pub use source::Toml;
#[cfg(feature = "yaml")]
pub use source::Yaml;
pub use source::{ConfigManager, Dynamic, Format, FormatId, ReloadTriggers};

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

    #[error("failed to parse config file '{}': {source}", .path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: crate::TemplateError,
    },

    /// The selected source file has no parser in the active format.
    #[error("unsupported config file format for '{}'", .path.display())]
    UnsupportedFormat { path: PathBuf },

    #[error("no configuration found at path '{path}'")]
    MissingPath { path: String },

    #[error("config substitution failed at '{path}': {source}")]
    Substitution {
        path: String,
        #[source]
        source: crate::TemplateError,
    },

    /// A resolver failed while answering a key read at load, such as `UPWELL_PROFILES`.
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
