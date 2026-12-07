//! The files an application may write changed settings back to (aquifer#65).

use std::path::PathBuf;

use crate::format::FormatId;

/// A file an application may write settings back to, and the format it is read with.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct WriteTarget {
    /// The file, as the plan names it.
    pub path: PathBuf,
    /// The format its source reads it with.
    pub format: FormatId,
}

impl WriteTarget {
    /// The file at `path`, read with the format `format`.
    pub fn new(path: impl Into<PathBuf>, format: FormatId) -> Self {
        Self {
            path: path.into(),
            format,
        }
    }
}
