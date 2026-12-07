//! The error from loading, merging, and binding configuration.

use std::error;
use std::fmt;
use std::path::PathBuf;

use super::{IncludeError, Invalid, SelectionError};
use crate::sources::Origin;

/// An error from loading, merging, or binding configuration.
///
/// One pointer wide, like [`std::io::Error`], so a `Result<T, ConfigError>` stays cheap to
/// return and a wrapping error can hold one by value. The detail is a [`ConfigErrorKind`],
/// read with [`kind`](ConfigError::kind) or taken with [`into_kind`](ConfigError::into_kind).
pub struct ConfigError(Box<ConfigErrorKind>);

impl ConfigError {
    /// What went wrong.
    pub fn kind(&self) -> &ConfigErrorKind {
        &self.0
    }

    /// Takes the detail out of the error.
    pub fn into_kind(self) -> ConfigErrorKind {
        *self.0
    }
}

impl From<ConfigErrorKind> for ConfigError {
    fn from(kind: ConfigErrorKind) -> Self {
        Self(Box::new(kind))
    }
}

impl fmt::Debug for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, formatter)
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

impl error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        self.0.source()
    }
}

/// What went wrong while loading, merging, or binding configuration: the detail of a
/// [`ConfigError`].
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigErrorKind {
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

    /// The base [`Defaults`](crate::Defaults) set `key` (dotted, relative to `path`) under the
    /// path a type is bound at, and the type, `type_name`, has no field or serde alias of that
    /// name: the first typed read of that binding fails. Only keys are named, never a value.
    #[error("the base defaults set '{key}' under '{path}', which is not a field of {type_name}")]
    UnknownDefault {
        path: String,
        key: String,
        type_name: &'static str,
    },

    /// The value of `type_name` read at `path` decoded, and its
    /// [`validate`](crate::Config::validate) hook rejected it. Each violation's path is the full
    /// config path; no violation quotes a value.
    #[error("invalid config at '{path}' ({type_name}): {invalid}")]
    Invalid {
        path: String,
        type_name: &'static str,
        invalid: Invalid,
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

#[cfg(test)]
mod tests;
