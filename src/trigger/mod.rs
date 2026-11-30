//! Pluggable reload triggers and watchers, and the driver that runs the reloads.
//!
//! A reload has three parts: something asks for it (a [`Trigger`], or a [`Watcher`] that
//! observes the target's sources), something decides when it runs (the [`ReloadDriver`]: one
//! reload at a time, bursts coalesced, panics contained), and something performs it (a
//! [`ReloadTarget`] such as a [`Reloader`](crate::Reloader)).
//!
//! The traits and the synchronous [`ReloadDriver`] need only `std`. `ConfigManager` records
//! nothing about them: starting a driver returns a [`DriverHandle`], and dropping or stopping
//! the handle ends the triggers.

mod driver;
mod error;
pub(crate) mod registry;
pub(crate) mod report;
pub(crate) mod requests;
pub(crate) mod slot;
mod target;
#[cfg(test)]
pub(crate) mod testing;

pub use driver::{DriverHandle, ReloadDriver};
pub use error::TriggerError;
pub use requests::{ReloadRequests, Trigger, Watcher};
pub use target::{AsyncReloadTarget, ReloadCause, ReloadSummary, ReloadTarget, WatchHint};
