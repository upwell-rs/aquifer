//! The error of starting and re-arming triggers and watchers.

use std::error::Error;
use std::io;

/// Why a driver, trigger or watcher could not start or re-arm. It names causes, never config
/// values.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TriggerError {
    /// An async driver was started outside a runtime.
    #[error("no async runtime is running")]
    NoRuntime,

    /// The driver thread could not be spawned.
    #[error("failed to spawn the reload driver thread")]
    Spawn(#[source] io::Error),

    /// A signal handler could not be installed.
    #[error("failed to install the {signal} handler")]
    Signal {
        /// The signal's name, such as `SIGHUP`.
        signal: &'static str,
        /// The operating system's error.
        #[source]
        source: io::Error,
    },

    /// A file watcher failed (its backend's error, boxed so no foreign type is in the API).
    #[error("the file watcher failed")]
    Watch(#[source] Box<dyn Error + Send + Sync>),

    /// A third-party trigger or watcher failed.
    #[error("the trigger failed")]
    Other(#[source] Box<dyn Error + Send + Sync>),
}
