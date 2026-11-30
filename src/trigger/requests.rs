//! How triggers and watchers ask a driver for reloads.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use super::{ReloadCause, TriggerError, WatchHint};

/// The debounce given to every watcher unless the driver says otherwise.
pub(crate) const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(250);

/// Where a driver collects requests. Each driver (synchronous, tokio) has its own.
pub(crate) trait Inbox: Send + Sync {
    /// Records a request due after `debounce`; `false` once the driver has stopped.
    fn request(&self, cause: ReloadCause, debounce: Duration) -> bool;

    /// Asks for a re-arm without a reload; `false` once the driver has stopped.
    fn rearm(&self) -> bool;

    fn is_closed(&self) -> bool;
}

/// Asks a running driver for reloads. Cheap to clone, `Send + Sync`, usable from any thread or
/// task, and never blocks.
///
/// A burst of requests leaves one pending reload, and a request that arrives while a reload
/// runs causes exactly one more.
#[derive(Clone)]
pub struct ReloadRequests {
    inbox: Arc<dyn Inbox>,
    debounce: Duration,
}

impl ReloadRequests {
    pub(crate) fn new(inbox: Arc<dyn Inbox>, debounce: Duration) -> Self {
        Self { inbox, debounce }
    }

    /// Requests a reload, merging into a pending request if there is one. Returns `false` once
    /// the driver has stopped.
    pub fn request(&self, cause: ReloadCause) -> bool {
        self.inbox.request(cause, self.debounce)
    }

    /// Asks the driver to re-read the target's hints and re-arm its watchers, without a reload.
    /// For a watcher that learns its watch set is stale, such as a directory that appeared.
    /// Never blocks; returns `false` once the driver has stopped.
    pub fn rearm(&self) -> bool {
        self.inbox.rearm()
    }

    /// Whether the driver has stopped.
    pub fn is_closed(&self) -> bool {
        self.inbox.is_closed()
    }
}

impl fmt::Debug for ReloadRequests {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReloadRequests")
            .field("debounce", &self.debounce)
            .field("closed", &self.is_closed())
            .finish()
    }
}

/// Anything that requests reloads: a signal, a timer, an admin endpoint.
///
/// Custom triggers report [`ReloadCause::Requested`]. A trigger works under every driver,
/// because [`ReloadRequests`] hides which one runs it.
pub trait Trigger: Send + 'static {
    /// Starts requesting reloads through `requests`. Must return promptly: a trigger that waits
    /// on something runs that wait on its own thread or task.
    fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError>;

    /// Stops requesting reloads. Idempotent. Requests made after the driver stopped are ignored
    /// anyway.
    fn stop(&mut self);
}

/// A trigger that observes the target's sources.
pub trait Watcher: Trigger {
    /// Replaces what is watched with `hints`. Called once after `start`, then after every
    /// reload attempt (committed, failed or panicked) whose hints changed, and on
    /// `DriverHandle::rearm` and `ReloadRequests::rearm`.
    fn arm(&mut self, hints: &[WatchHint]) -> Result<(), TriggerError>;
}
