//! Writing changed settings back to the config file they were read from (aquifer#65), behind
//! the `write` feature.
//!
//! An edit names one file of the configuration, a [`WriteTarget`](crate::WriteTarget), and
//! records its changes on a [`FileEdit`], which checks each one against the file's own tree as
//! it is made. The recorded edits are then written with the file's format, found statically
//! through the format set's [`EditSet`](crate::format::EditSet), and the
//! [`Reloader`](crate::Reloader) publishes them: see
//! [`Reloader::edit_file`](crate::Reloader::edit_file), [`StagedEdit`] and [`WriteReport`].

mod editor;
mod error;
mod file_edit;
mod secrets;
mod tree;
mod verify;

pub use crate::reload::edit::{StagedEdit, WriteReport};
pub(crate) use editor::{apply, not_in_set};
pub use error::{WriteError, WriteErrorKind};
pub use file_edit::FileEdit;
pub(crate) use secrets::SecretPaths;
pub(crate) use verify::same_tree;
