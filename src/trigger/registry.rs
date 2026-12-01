//! The triggers and watchers of one driver, shared by the driver and its handle.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::requests::Inbox;
use super::{ReloadCause, ReloadRequests, Trigger, TriggerError, WatchHint, Watcher, report};

/// Locks `mutex`, recovering a poisoned lock: the guarded state stays valid, and the lock is
/// never held across user code that could poison it twice.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a driver started: its triggers, its watchers and the hints the watchers hold.
pub(crate) struct Registry {
    triggers: Mutex<Vec<Box<dyn Trigger>>>,
    watchers: Mutex<Vec<Box<dyn Watcher>>>,
    armed: Mutex<HashSet<WatchHint>>,
    has_watchers: bool,
}

impl Registry {
    pub(crate) fn new(triggers: Vec<Box<dyn Trigger>>, watchers: Vec<Box<dyn Watcher>>) -> Self {
        Self {
            has_watchers: !watchers.is_empty(),
            triggers: Mutex::new(triggers),
            watchers: Mutex::new(watchers),
            armed: Mutex::new(HashSet::new()),
        }
    }

    /// Starts every trigger (no debounce) and watcher (`debounce`), then arms the watchers
    /// with `hints`. A failure stops what was started and returns the error.
    pub(crate) fn start(
        &self,
        inbox: &Arc<dyn Inbox>,
        debounce: Duration,
        hints: &[WatchHint],
    ) -> Result<(), TriggerError> {
        let result = self.start_all(inbox, debounce, hints);

        if result.is_err() {
            self.stop();
        }

        result
    }

    fn start_all(
        &self,
        inbox: &Arc<dyn Inbox>,
        debounce: Duration,
        hints: &[WatchHint],
    ) -> Result<(), TriggerError> {
        for trigger in lock(&self.triggers).iter_mut() {
            trigger.start(ReloadRequests::new(Arc::clone(inbox), Duration::ZERO))?;
        }

        for watcher in lock(&self.watchers).iter_mut() {
            watcher.start(ReloadRequests::new(Arc::clone(inbox), debounce))?;
            watcher.arm(hints)?;
        }

        *lock(&self.armed) = hints.iter().cloned().collect();

        Ok(())
    }

    /// Re-arms the watchers with `hints` when they differ from the armed set, or when `force`
    /// is set. Returns whether the hints changed and watchers hold them, which asks for a
    /// follow-up reload. `None` (the target panicked reading its hints) changes nothing.
    pub(crate) fn rearm(&self, hints: Option<Vec<WatchHint>>, force: bool) -> bool {
        let Some(hints) = hints else {
            return false;
        };

        if !self.has_watchers {
            return false;
        }

        let set: HashSet<WatchHint> = hints.iter().cloned().collect();
        let mut armed = lock(&self.armed);
        let changed = *armed != set;

        if !changed && !force {
            return false;
        }

        self.arm_all(&hints);
        *armed = set;

        changed
    }

    /// [`rearm`](Self::rearm)s, and when the hints changed and `follow_up` is set queues one
    /// reload at once. It covers the gap between the reload and the new watch, so a file
    /// written in that gap is not missed: after a commit, and after a failure whose hints
    /// changed, such as an include that has no file yet. Only changed hints follow up, so the
    /// chain ends: a follow-up that leaves the armed set as it was, committed or failed, queues
    /// nothing, and a broken config cannot loop. After a panic `follow_up` is unset.
    pub(crate) fn rearm_and_follow_up(
        &self,
        inbox: &dyn Inbox,
        hints: Option<Vec<WatchHint>>,
        force: bool,
        follow_up: Option<ReloadCause>,
    ) {
        if self.rearm(hints, force)
            && let Some(cause) = follow_up
        {
            inbox.request(cause, Duration::ZERO);
        }
    }

    fn arm_all(&self, hints: &[WatchHint]) {
        for watcher in lock(&self.watchers).iter_mut() {
            match catch_unwind(AssertUnwindSafe(|| watcher.arm(hints))) {
                Ok(Ok(())) => {}
                Ok(Err(error)) => report::rearm_failed(&error),
                Err(_) => report::rearm_panicked(),
            }
        }
    }

    /// Stops every trigger and watcher. A panic in a user's `stop` is contained: this runs
    /// from `Drop`.
    pub(crate) fn stop(&self) {
        for trigger in lock(&self.triggers).iter_mut() {
            let _ = catch_unwind(AssertUnwindSafe(|| trigger.stop()));
        }

        for watcher in lock(&self.watchers).iter_mut() {
            let _ = catch_unwind(AssertUnwindSafe(|| watcher.stop()));
        }
    }
}
