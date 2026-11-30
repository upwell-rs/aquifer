//! The synchronous driver's inbox: the slot behind a lock, woken through a condition variable.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::super::ReloadCause;
use super::super::registry::lock;
use super::super::requests::Inbox;
use super::super::slot::{Slot, Step};

/// Collects requests for the driver thread.
pub(crate) struct SyncInbox {
    slot: Mutex<Slot>,
    wake: Condvar,
    epoch: Instant,
}

impl SyncInbox {
    pub(crate) fn new() -> Self {
        Self {
            slot: Mutex::new(Slot::default()),
            wake: Condvar::new(),
            epoch: Instant::now(),
        }
    }

    /// Blocks until a reload is due, a re-arm is asked for, or the inbox closes.
    pub(crate) fn wait(&self) -> Step {
        let mut slot = lock(&self.slot);

        loop {
            let step = slot.next(self.epoch.elapsed());

            slot = match step {
                Step::Wait(None) => self.wake.wait(slot).unwrap_or_else(PoisonError::into_inner),

                Step::Wait(Some(timeout)) => {
                    self.wake
                        .wait_timeout(slot, timeout)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }

                step => return step,
            };
        }
    }

    /// Stops the driver at once, dropping a pending reload. Returns whether this call closed
    /// the inbox, so shutdown work runs once.
    pub(crate) fn close(&self) -> bool {
        let mut slot = lock(&self.slot);
        let was_open = !slot.is_closed();

        slot.close();
        drop(slot);
        self.wake.notify_all();

        was_open
    }

    /// Asks the driver to re-read the hints and re-arm.
    pub(crate) fn request_rearm(&self) -> bool {
        let accepted = lock(&self.slot).request_rearm();

        self.wake.notify_all();

        accepted
    }

    /// Refuses new requests but lets the pending reload run, then the driver stops.
    #[cfg(test)]
    pub(crate) fn finish(&self) {
        lock(&self.slot).finish();
        self.wake.notify_all();
    }
}

impl Inbox for SyncInbox {
    fn request(&self, cause: ReloadCause, debounce: Duration) -> bool {
        let accepted = lock(&self.slot).push(cause, self.epoch.elapsed(), debounce);

        self.wake.notify_all();

        accepted
    }

    fn rearm(&self) -> bool {
        self.request_rearm()
    }

    fn is_closed(&self) -> bool {
        lock(&self.slot).is_closed()
    }
}
