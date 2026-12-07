//! Writing changed settings back to the config file they were read from (aquifer#65), behind
//! the `write` feature.
//!
//! An edit names one file of the configuration, a [`WriteTarget`](crate::WriteTarget), and is
//! written with the file's format, found statically through the format set's
//! [`EditSet`](crate::format::EditSet).

mod error;
#[allow(
    dead_code,
    reason = "only the reloader's edit transaction calls it (aquifer#65)"
)]
mod verify;

pub use error::{WriteError, WriteErrorKind};
#[allow(
    unused_imports,
    reason = "only the reloader's edit transaction calls it (aquifer#65)"
)]
pub(crate) use verify::same_tree;
