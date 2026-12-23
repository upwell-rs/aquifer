//! The error from writing changed settings back to a config file.

use std::error;
use std::fmt;
use std::path::PathBuf;

use crate::format::{FormatError, FormatId, RenderError};
use crate::sources::WriteTarget;
use crate::{ReloadError, TemplateError};

/// A failed write-back.
///
/// One pointer wide, like [`ConfigError`](crate::ConfigError), so a `Result<T, WriteError>`
/// stays cheap to return and a caller's error can hold one by value. The detail is a
/// [`WriteErrorKind`], read with [`kind`](WriteError::kind) or taken with
/// [`into_kind`](WriteError::into_kind).
#[must_use]
pub struct WriteError(Box<WriteErrorKind>);

impl WriteError {
    /// What went wrong.
    pub fn kind(&self) -> &WriteErrorKind {
        &self.0
    }

    /// Takes the detail out of the error.
    pub fn into_kind(self) -> WriteErrorKind {
        *self.0
    }
}

impl From<WriteErrorKind> for WriteError {
    fn from(kind: WriteErrorKind) -> Self {
        Self(Box::new(kind))
    }
}

impl fmt::Debug for WriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, formatter)
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

impl error::Error for WriteError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        self.0.source()
    }
}

/// Why a write-back failed: the detail of a [`WriteError`]. Messages name paths, keys and
/// formats, never a value.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
#[must_use]
pub enum WriteErrorKind {
    /// The configuration marks no file as writable.
    #[error("the configuration has no writable file")]
    NoWritableSource,

    /// The path is not one of the configuration's write targets.
    #[error("'{}' is not a writable file of this configuration", .path.display())]
    NotWritable { path: PathBuf },

    /// No format of the reloader's set has the write target's format id.
    #[error("no format of the set reads '{}' ({format})", .path.display())]
    NotInSet { path: PathBuf, format: FormatId },

    /// The property path is empty or has a segment outside `[A-Za-z0-9_-]+`.
    #[error("invalid property path '{path}'")]
    InvalidPath { path: String },

    /// An ancestor of the path, `at`, holds something other than a table in the file.
    #[error("cannot write '{path}': '{at}' is not a table")]
    NotATable { path: String, at: String },

    /// The path is, lies below, or writes a table containing a field a bound type declares as
    /// a [`Secret`](crate::Secret).
    #[error("'{path}' holds a secret and cannot be written")]
    Secret { path: String },

    /// The file holds a `${…}` template at the path, which the edit did not opt to replace.
    #[error("'{path}' is a placeholder template in the file")]
    Templated { path: String },

    /// The value could not be serialized into a config tree.
    #[error("cannot serialize the value for '{path}'")]
    Serialize { path: String },

    /// The format's editor refused the change: the format cannot hold the value, or the editor
    /// cannot make the change without changing what else the file means. The [`FormatError`] has
    /// the key [`path`](FormatError::path) and a fixed [`reason`](FormatError::reason), and no
    /// source, since an editor's own error may quote the file.
    #[error("{0}")]
    Edit(FormatError),

    /// A tree could not be rendered. An edit never fails with it (see
    /// [`Edit`](WriteErrorKind::Edit)); it lets a caller that renders text itself report the
    /// failure as a [`WriteError`].
    #[error(transparent)]
    Render(#[from] RenderError),

    /// The file is not valid in its format, so nothing can edit it.
    #[error("failed to parse '{}'", .path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: TemplateError,
    },

    /// The edited text does not read back as the edit.
    #[error("the edited '{}' does not read back as the edit", .target.path.display())]
    Verify { target: WriteTarget },

    /// The file changed on disk between reading and writing it.
    #[error("'{}' changed on disk during the edit", .target.path.display())]
    Conflict { target: WriteTarget },

    /// A bound type rejected the edited configuration, so nothing was written.
    #[error("the edit was rejected and not written")]
    Rejected(#[source] ReloadError),

    /// The file was written, but publishing it failed.
    #[error("'{}' was written, but reloading it failed", .target.path.display())]
    Reload {
        target: WriteTarget,
        #[source]
        source: ReloadError,
    },

    /// Reading or writing the file failed.
    #[error("failed to write '{}'", .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[cfg(test)]
mod tests;
