//! What a driver reloads, and why a reload runs.

use std::fmt::Display;
use std::path::PathBuf;

/// Something a [`ReloadDriver`](super::ReloadDriver) reloads synchronously.
/// [`Reloader`](crate::Reloader) implements it.
///
/// A driver owns its target behind an `Arc`, so the target needs no `Clone`. The `Display` of
/// [`Error`](Self::Error) must not contain resolved config values: drivers log it.
pub trait ReloadTarget: Send + Sync + 'static {
    /// The error a failed reload reports.
    type Error: Display + Send + 'static;

    /// What a watcher should observe now. Called at start and after every reload.
    fn watch_hints(&self) -> Vec<WatchHint>;

    /// Runs one complete reload requested by `cause`.
    fn trigger_reload(&self, cause: ReloadCause) -> Result<ReloadSummary, Self::Error>;
}

/// Something a driver reloads asynchronously, such as a framework whose reload runs async
/// hooks. A plain [`std::future::Future`], so any runtime can run it; the synchronous driver
/// cannot, and only an async driver (such as `aquifer::tokio::ReloadDriver`) accepts it.
///
/// The `Display` of [`Error`](Self::Error) must not contain resolved config values.
pub trait AsyncReloadTarget: Send + Sync + 'static {
    /// The error a failed reload reports.
    type Error: Display + Send + 'static;

    /// What a watcher should observe now. Called at start and after every reload.
    fn watch_hints(&self) -> Vec<WatchHint>;

    /// Runs one complete reload requested by `cause`.
    fn trigger_reload(
        &self,
        cause: ReloadCause,
    ) -> impl Future<Output = Result<ReloadSummary, Self::Error>> + Send;
}

/// What a watcher should observe so that a change triggers a reload. A hint may name something
/// that does not exist yet.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum WatchHint {
    /// A file. Watchers observe its directory, since editors replace files.
    File(PathBuf),
    /// A directory whose listing matters, such as a `conf.d`. Watchers observe it, or its
    /// nearest existing ancestor while it is absent.
    Dir(PathBuf),
}

/// What requested a reload.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReloadCause {
    /// A programmatic request, such as an injected runtime reloader, a direct call or a custom
    /// [`Trigger`](super::Trigger).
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
