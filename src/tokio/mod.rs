//! Reload drivers on a tokio runtime (the `tokio` feature).
//!
//! [`ReloadDriver`] runs the same [`Trigger`](crate::Trigger)s and
//! [`Watcher`](crate::Watcher)s as the synchronous driver, on the current tokio runtime, and
//! also accepts an [`AsyncReloadTarget`](crate::AsyncReloadTarget). [`Sighup`] reloads on
//! `SIGHUP`. Inside aquifer this module shadows the `tokio` crate, so the crate is written
//! `::tokio` here.

mod driver;
mod inbox;
mod runner;
#[cfg(unix)]
mod sighup;

pub use driver::{DriverHandle, ReloadDriver};
#[cfg(unix)]
pub use sighup::Sighup;
