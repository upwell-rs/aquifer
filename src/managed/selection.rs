//! Why a profile or environment selection is invalid.

/// Why a selection is invalid, the reason of [`ConfigErrorKind::InvalidSelection`].
///
/// It names an entry by its position, never by its name, since names may come from the
/// environment. A position counts the entries of one selector from 0: the names of a `Given`
/// list or an array, or the comma-separated entries of a string, empty ones included.
///
/// [`ConfigErrorKind::InvalidSelection`]: crate::ConfigErrorKind::InvalidSelection
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SelectionError {
    /// The entry is not a valid file name: it must match `[A-Za-z0-9_-][A-Za-z0-9_.-]*`.
    #[error("entry {position} is not a valid name")]
    InvalidName {
        /// The entry's position in its selector.
        position: usize,
    },

    /// A base key holds something other than a string or an array of strings.
    #[error("the value is neither a string nor a list of strings")]
    NotAList,

    /// A profile's files are the root's own.
    #[error("entry {position} names the root file")]
    RootFile {
        /// The entry's position in its selector.
        position: usize,
    },

    /// The environment selector yielded more than one name.
    #[error("more than one environment is selected")]
    MultipleEnvironments,

    /// The selected environment has no file.
    #[error("the selected environment has no file")]
    NoFile,

    /// A base key cannot select the environment, since no file is read before it.
    #[error("a base key cannot select the environment")]
    BaseKeyForEnvironment,
}
