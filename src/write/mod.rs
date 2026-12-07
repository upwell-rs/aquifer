//! Writing changed settings back to the config file they were read from (aquifer#65), behind
//! the `write` feature.
//!
//! An edit names one file of the configuration, a [`WriteTarget`](crate::WriteTarget), and
//! records its changes on a [`FileEdit`], which checks each one against the file's own tree as
//! it is made. The recorded edits are then written with the file's format, found statically
//! through the format set's [`EditSet`](crate::format::EditSet).

mod error;
mod file_edit;
#[allow(
    dead_code,
    reason = "only the reloader's edit transaction calls it (aquifer#65)"
)]
mod secrets;
#[allow(
    dead_code,
    reason = "only the reloader's edit transaction calls it (aquifer#65)"
)]
mod verify;

pub use error::{WriteError, WriteErrorKind};
pub use file_edit::FileEdit;
pub(crate) use secrets::SecretPaths;
#[allow(
    unused_imports,
    reason = "only the reloader's edit transaction calls it (aquifer#65)"
)]
pub(crate) use verify::same_tree;
