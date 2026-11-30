//! The `SIGHUP` trigger.

use ::tokio::signal::unix::{SignalKind, signal};
use ::tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::{ReloadCause, ReloadRequests, Trigger, TriggerError};

/// Reloads on `SIGHUP`, through tokio's signal handling. Unix only: naming it elsewhere is a
/// compile error, not a silently skipped request.
///
/// `start` installs the handler at once and must run inside a tokio runtime; it fails with
/// [`TriggerError::Signal`] when the operating system refuses.
#[derive(Debug, Default)]
pub struct Sighup {
    task: Option<JoinHandle<()>>,
}

impl Sighup {
    /// A `SIGHUP` trigger, not yet started.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Trigger for Sighup {
    fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError> {
        self.stop();

        let mut hangup = signal(SignalKind::hangup()).map_err(|source| TriggerError::Signal {
            signal: "SIGHUP",
            source,
        })?;

        info!(target: "aquifer", "reloading configuration on SIGHUP");

        self.task = Some(::tokio::spawn(async move {
            while hangup.recv().await.is_some() {
                requests.request(ReloadCause::Signal);
            }

            warn!(target: "aquifer", "SIGHUP reload trigger stopped unexpectedly");
        }));

        Ok(())
    }

    fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}
