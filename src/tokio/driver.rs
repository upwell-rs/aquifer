//! The tokio driver: reloads on a task of the current runtime.

use std::sync::Arc;
use std::time::Duration;

use ::tokio::runtime::Handle;
use ::tokio::task::JoinHandle;

use super::inbox::AsyncInbox;
use super::runner::{Blocking, Runner, Spawned};
use crate::trigger::registry::Registry;
use crate::trigger::requests::{DEFAULT_DEBOUNCE, Inbox};
use crate::trigger::slot::Step;
use crate::{
    AsyncReloadTarget, ReloadCause, ReloadRequests, ReloadTarget, Trigger, TriggerError, Watcher,
};

/// Runs reloads of one target from triggers and watchers on the current tokio runtime.
///
/// The same coalescing slot, debounce and re-arming as the synchronous
/// [`ReloadDriver`](crate::ReloadDriver); each reload runs in its own task, so a panic is
/// contained and the driver stays active.
pub struct ReloadDriver {
    runner: Arc<dyn Runner>,
    triggers: Vec<Box<dyn Trigger>>,
    watchers: Vec<Box<dyn Watcher>>,
    debounce: Duration,
}

impl ReloadDriver {
    /// A driver for a synchronous target such as [`Reloader`](crate::Reloader), reloaded with
    /// `spawn_blocking`.
    pub fn new(target: impl ReloadTarget) -> Self {
        Self::with_runner(Arc::new(Blocking(Arc::new(target))))
    }

    /// A driver for an async target, each reload in its own task.
    pub fn new_async(target: impl AsyncReloadTarget) -> Self {
        Self::with_runner(Arc::new(Spawned(Arc::new(target))))
    }

    fn with_runner(runner: Arc<dyn Runner>) -> Self {
        Self {
            runner,
            triggers: Vec::new(),
            watchers: Vec::new(),
            debounce: DEFAULT_DEBOUNCE,
        }
    }

    /// The debounce given to every watcher (default 250 ms). Triggers get none.
    pub fn debounce(mut self, debounce: Duration) -> Self {
        self.debounce = debounce;

        self
    }

    /// Adds a trigger.
    pub fn trigger(mut self, trigger: impl Trigger) -> Self {
        self.triggers.push(Box::new(trigger));

        self
    }

    /// Adds a watcher.
    pub fn watcher(mut self, watcher: impl Watcher) -> Self {
        self.watchers.push(Box::new(watcher));

        self
    }

    /// Spawns the driver task on the current runtime, starts every trigger and arms the
    /// watchers with the target's current hints. Fails with [`TriggerError::NoRuntime`]
    /// outside a runtime; a failure stops what was started.
    pub fn start(self) -> Result<DriverHandle, TriggerError> {
        let runtime = Handle::try_current().map_err(|_| TriggerError::NoRuntime)?;
        let inbox = Arc::new(AsyncInbox::new());
        let registry = Arc::new(Registry::new(self.triggers, self.watchers));
        let dyn_inbox: Arc<dyn Inbox> = inbox.clone();
        let hints = self.runner.hints().unwrap_or_default();

        registry.start(&dyn_inbox, self.debounce, &hints)?;

        let task = runtime.spawn(run_loop(self.runner, inbox.clone(), registry.clone()));

        Ok(DriverHandle {
            inbox,
            registry,
            task: Some(task),
        })
    }
}

/// A running driver. Dropping it stops the triggers and watchers and aborts the driver task.
#[must_use = "dropping the handle stops the triggers and watchers"]
pub struct DriverHandle {
    inbox: Arc<AsyncInbox>,
    registry: Arc<Registry>,
    task: Option<JoinHandle<()>>,
}

impl DriverHandle {
    /// A handle for requesting reloads through the driver, so they coalesce with triggered
    /// ones. It adds no debounce.
    pub fn requests(&self) -> ReloadRequests {
        ReloadRequests::new(self.inbox.clone(), Duration::ZERO)
    }

    /// Re-reads the target's hints and re-arms the watchers. For commits made outside the
    /// driver.
    pub fn rearm(&self) {
        self.inbox.request_rearm();
    }

    /// Stops every trigger and watcher, lets a reload in progress finish, and waits until the
    /// driver task has exited.
    pub async fn stop(mut self) {
        self.shutdown();

        if let Some(task) = self.task.take() {
            // A panic that escaped the loop has nothing left to report: the driver is gone.
            let _ = task.await;
        }
    }

    fn shutdown(&self) {
        if self.inbox.close() {
            self.registry.stop();
        }
    }
}

impl Drop for DriverHandle {
    /// Stops every trigger and watcher, closes the inbox and aborts the driver task. A reload
    /// task already running was spawned separately and still completes.
    fn drop(&mut self) {
        self.shutdown();

        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Runs reloads as requests become due, until the inbox closes.
async fn run_loop(runner: Arc<dyn Runner>, inbox: Arc<AsyncInbox>, registry: Arc<Registry>) {
    loop {
        match inbox.wait().await {
            Step::Stop => return,

            Step::Rearm => {
                let follow_up = Some(ReloadCause::Requested);

                registry.rearm_and_follow_up(&*inbox, runner.hints(), true, follow_up);
            }

            Step::Run(pending) => {
                let committed = runner.reload(pending.cause, pending.coalesced).await;
                let follow_up = committed.then_some(pending.cause);

                registry.rearm_and_follow_up(&*inbox, runner.hints(), false, follow_up);
            }

            Step::Wait(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
