//! Editing a config file through the reloader and publishing the edit (aquifer#65), behind the
//! `write` feature.
//!
//! An edit runs under the reloader's edit lock: it reads the write target, records its changes
//! on a [`FileEdit`](crate::write::FileEdit), writes them with the file's format, verifies that
//! the result reads back as the edit, and stages the reload that reads it
//! ([`StagedEdit`]). Committing checks that the file is unchanged on disk, replaces it
//! atomically, and commits that reload.

mod atomic;
mod lock;
mod report;
mod section;
mod staged;
mod transaction;

pub(crate) use lock::EditLock;
pub use report::WriteReport;
pub(crate) use section::{committed, record_changes, serialized};
pub use staged::StagedEdit;
pub(crate) use transaction::stage;
