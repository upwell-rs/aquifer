//! The synchronous driver: reloads on its own thread, with no async runtime.

mod inbox;
mod runner;

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use self::inbox::SyncInbox;
use self::runner::{Blocking, Runner};
use super::registry::Registry;
use super::requests::{DEFAULT_DEBOUNCE, Inbox};
use super::slot::Step;
use super::{ReloadCause, ReloadRequests, ReloadTarget, Trigger, TriggerError, Watcher};

/// Runs reloads of one target from triggers and watchers, on its own thread.
///
/// Every trigger and watcher feeds one coalescing slot, and one thread runs the reloads one at
/// a time, so concurrent requests never race. Needs only `std`; nothing runs until
/// [`start`](Self::start).
pub struct ReloadDriver {
    runner: Arc<dyn Runner>,
    triggers: Vec<Box<dyn Trigger>>,
    watchers: Vec<Box<dyn Watcher>>,
    debounce: Duration,
}

impl ReloadDriver {
    /// A driver for `target`, with no triggers or watchers yet.
    pub fn new(target: impl ReloadTarget) -> Self {
        Self {
            runner: Arc::new(Blocking(Arc::new(target))),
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

    /// Spawns the driver thread (`aquifer-reload`), starts every trigger and watcher, and arms
    /// the watchers with the target's current hints. A failure stops what was started and
    /// returns the error.
    pub fn start(self) -> Result<DriverHandle, TriggerError> {
        let inbox = Arc::new(SyncInbox::new());
        let registry = Arc::new(Registry::new(self.triggers, self.watchers));
        let dyn_inbox: Arc<dyn Inbox> = inbox.clone();
        let hints = self.runner.hints().unwrap_or_default();

        registry.start(&dyn_inbox, self.debounce, &hints)?;

        let thread = thread::Builder::new().name("aquifer-reload".into()).spawn({
            let (runner, inbox, registry) = (self.runner, inbox.clone(), registry.clone());

            move || run_loop(&*runner, &inbox, &registry)
        });

        match thread {
            Ok(thread) => Ok(DriverHandle {
                inbox,
                registry,
                thread: Some(thread),
            }),

            Err(error) => {
                inbox.close();
                registry.stop();

                Err(TriggerError::Spawn(error))
            }
        }
    }
}

/// A running driver. Dropping it stops everything.
#[must_use = "dropping the handle stops the triggers and watchers"]
pub struct DriverHandle {
    inbox: Arc<SyncInbox>,
    registry: Arc<Registry>,
    thread: Option<JoinHandle<()>>,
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

    /// Stops every trigger and watcher, then waits until the driver thread has exited. A reload
    /// in progress finishes first.
    pub fn stop(mut self) {
        self.shutdown();

        if let Some(thread) = self.thread.take() {
            // A panic that escaped the loop has nothing left to report: the driver is gone.
            let _ = thread.join();
        }
    }

    fn shutdown(&self) {
        if self.inbox.close() {
            self.registry.stop();
        }
    }
}

impl Drop for DriverHandle {
    /// Stops every trigger and watcher and closes the inbox. Does not wait: the thread exits
    /// after any reload in progress.
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Runs reloads as requests become due, until the inbox closes.
fn run_loop(runner: &dyn Runner, inbox: &SyncInbox, registry: &Registry) {
    loop {
        match inbox.wait() {
            Step::Stop => return,

            Step::Rearm => {
                let follow_up = Some(ReloadCause::Requested);

                registry.rearm_and_follow_up(inbox, runner.hints(), true, follow_up);
            }

            Step::Run(pending) => {
                let committed = runner.reload(pending.cause, pending.coalesced);
                let follow_up = committed.then_some(pending.cause);

                registry.rearm_and_follow_up(inbox, runner.hints(), false, follow_up);
            }

            Step::Wait(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
