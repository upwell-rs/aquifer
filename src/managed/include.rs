//! Why a file's includes cannot be loaded.

use std::fmt;

use crate::sources::Origin;

/// Why a file's includes cannot be loaded, the reason of [`ConfigErrorKind::Include`], whose
/// `origin` is the including file.
///
/// It reads as a predicate of that file: `'dev.toml' includes 'redis', which matches no file`.
/// It names include names, which come from files, and origins, never a config value.
///
/// [`ConfigErrorKind::Include`]: crate::ConfigErrorKind::Include
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum IncludeError {
    /// No file exists for an included name.
    #[error("includes '{name}', which matches no file (searched: {})", .searched.join(", "))]
    Missing {
        /// The included name.
        name: String,
        /// The file extensions searched for it.
        searched: Vec<String>,
    },

    /// An entry of the include key is not a valid name: it must match
    /// `[A-Za-z0-9_-][A-Za-z0-9_.-]*`.
    #[error("has include entry {position}, which is not a valid name")]
    InvalidName {
        /// The entry's position in the include list, counted from 0.
        position: usize,
    },

    /// The include key holds something other than a name or an array of names.
    #[error("has an include key that is neither a string nor a list of strings")]
    NotAList,

    /// The includes form a cycle, or lead back to the root.
    #[error("is part of an include cycle: {}", Chain(.chain))]
    Cycle {
        /// The files along the cycle, the first repeated at the end.
        chain: Vec<Origin>,
    },

    /// An include sits more than `limit` levels below the root or a profile.
    #[error("includes files nested more than {limit} levels deep")]
    TooDeep {
        /// The configured depth.
        limit: usize,
    },

    /// More than `limit` distinct files are included in one load.
    #[error("includes more files than the {limit} one load allows")]
    TooMany {
        /// The most files one load may include.
        limit: usize,
    },
}

/// A cycle's files, by file name, joined by arrows.
struct Chain<'a>(&'a [Origin]);

impl fmt::Display for Chain<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, origin) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(" → ")?;
            }

            match origin.path().and_then(|path| path.file_name()) {
                Some(name) => write!(f, "{}", name.to_string_lossy())?,
                None => write!(f, "{origin}")?,
            }
        }

        Ok(())
    }
}
