//! A framework-free live reloader.
//!
//! [`Reloader`] owns a loaded [`ConfigManager`](crate::ConfigManager) and hands out typed
//! [`Live<T>`] handles. A reload is staged ([`Reloader::stage`]), can be inspected and
//! validated ([`StagedReload::changed`], [`StagedReload::value`]), and is published atomically
//! by [`StagedReload::commit`] or abandoned by dropping it.
//!
//! The reloader takes no locks. A commit is a compare-and-swap from the state it was staged
//! from, so a reload that raced another commit or a new binding fails with
//! [`ReloadError::Stale`] and publishes nothing.

mod binding;
#[cfg(feature = "write")]
pub(crate) mod edit;
mod error;
mod live;
mod reloader;
mod staged;
mod state;

pub use error::ReloadError;
pub use live::Live;
pub use reloader::Reloader;
pub use staged::{Changed, StagedReload};

#[cfg(all(test, feature = "toml"))]
mod tests;
