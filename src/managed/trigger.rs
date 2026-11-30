//! The runtime-agnostic side of automatic config reloads.
//!
//! A [`ConfigManager`] only records which triggers it requests ([`ReloadTriggers`]). Running
//! them needs a runtime, so it lives in a companion crate such as `aquifer-tokio`, which drives
//! any [`ReloadTarget`] (such as a [`Reloader`](crate::Reloader)) from `SIGHUP` or file changes,
//! so triggered reloads take the same path as a manual one.
//!
//! [`ConfigManager`]: super::ConfigManager
//! [`ReloadTriggers`]: super::ReloadTriggers

use std::fmt::Display;
use std::path::PathBuf;

/// A reload operation that an automatic reload trigger drives.
///
/// [`Reloader`](crate::Reloader) implements it; a framework with its own transactional reload
/// implements it so triggered reloads take that path too. The future is a plain
/// [`std::future::Future`], so any runtime can run it.
pub trait ReloadTarget: Clone + Send + Sync + 'static {
    /// The error a failed reload reports.
    type Error: Display + Send + 'static;

    /// A snapshot of the config source files a file-watch trigger observes.
    fn sources(&self) -> Vec<PathBuf>;

    /// Runs one complete reload requested by `cause`.
    fn trigger_reload(
        &self,
        cause: ReloadCause,
    ) -> impl Future<Output = Result<ReloadSummary, Self::Error>> + Send;
}

/// What requested a reload.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReloadCause {
    /// A programmatic request, such as an injected runtime reloader or a direct call.
    Requested,
    /// The process received `SIGHUP`.
    Signal,
    /// A watched config source file changed.
    FileWatch,
}

impl ReloadCause {
    /// The cause's stable snake-case name, as used in tracing and serialized reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Signal => "signal",
            Self::FileWatch => "file_watch",
        }
    }
}

impl std::fmt::Display for ReloadCause {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The loggable outcome of one triggered reload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReloadSummary {
    /// The config generation after the reload.
    pub generation: u64,
    /// How many bindings changed and were re-published.
    pub changed: usize,
}
