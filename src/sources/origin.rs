//! Where a layer came from, and whether its absence fails a load.

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};

/// Where a layer came from. Used in errors, logs and the manager's sources; never holds a
/// value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Origin {
    /// A file.
    File(PathBuf),
    /// An in-memory document, by its label (`<in-memory>` by default).
    Memory(Cow<'static, str>),
    /// The environment variables whose names start with `prefix`, as an [`Env`](super::Env)
    /// source reads them. Displayed as `env:<prefix>*`.
    Env { prefix: Cow<'static, str> },
    /// Anything else. `kind` names the source type (`"consul"`); `name` identifies the item
    /// and must not embed credentials.
    Custom { kind: &'static str, name: String },
}

impl Origin {
    /// The file's path, for a file.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Memory(_) | Self::Env { .. } | Self::Custom { .. } => None,
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => path.display().fmt(f),
            Self::Memory(label) => f.write_str(label),
            Self::Env { prefix } => write!(f, "env:{prefix}*"),
            Self::Custom { kind, name } => write!(f, "{kind}:{name}"),
        }
    }
}

/// Whether an absent source fails the load or is skipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    /// Absence fails the load.
    #[default]
    Required,
    /// Absence skips the source.
    Optional,
}
