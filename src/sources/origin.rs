//! Where a layer came from, and whether its absence fails a load.

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};

/// Where a layer came from. Used in errors, logs and the manager's sources; never holds a
/// value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub(crate) enum Origin {
    /// A file.
    File(PathBuf),
    /// An in-memory document, by its label (`<in-memory>` by default).
    Memory(Cow<'static, str>),
}

impl Origin {
    /// The file's path, for a file.
    pub(crate) fn path(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Memory(_) => None,
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => path.display().fmt(f),
            Self::Memory(label) => f.write_str(label),
        }
    }
}

/// Whether an absent source fails the load or is skipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Presence {
    /// Absence fails the load.
    #[default]
    Required,
    /// Absence skips the source.
    Optional,
}
