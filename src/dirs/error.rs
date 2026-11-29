//! Why application directories could not be resolved.

/// Why a layout could not be built from project metadata.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DirectoriesError {
    /// The platform reports no home directory for the current user.
    #[error("no home directory is available for application directories")]
    NoHome,

    /// A project name would not name a directory of its own: the application is empty, or a
    /// field is `.`, `..` or contains a path separator.
    #[error(
        "invalid {field} name {value:?}: it must not be `.` or `..`, contain a path separator, \
         or (for the application) be empty"
    )]
    InvalidName {
        /// Which field was invalid: `qualifier`, `organization` or `application`.
        field: &'static str,
        /// The rejected value.
        value: String,
    },
}
