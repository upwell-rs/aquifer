//! The tokio driver's inbox: the slot behind a lock, woken through a `Notify`.

use std::sync::Mutex;
use std::time::Duration;

use ::tokio::sync::Notify;
use ::tokio::time::{Instant, timeout};

use crate::ReloadCause;
use crate::trigger::registry::lock;
use crate::trigger::requests::Inbox;
use crate::trigger::slot::{Slot, Step};

/// Collects requests for the driver task. Time is tokio's, so a paused clock works.
pub(crate) struct AsyncInbox {
    slot: Mutex<Slot>,
    wake: Notify,
    epoch: Instant,
}

impl AsyncInbox {
    pub(crate) fn new() -> Self {
        Self {
            slot: Mutex::new(Slot::default()),
            wake: Notify::new(),
            epoch: Instant::now(),
        }
    }

    /// Waits until a reload is due, a re-arm is asked for, or the inbox closes.
    ///
    /// `Notify` keeps one permit for a wake-up that arrives while the task is not waiting, so a
    /// request between reading the slot and waiting is never lost.
    pub(crate) async fn wait(&self) -> Step {
        loop {
            let step = lock(&self.slot).next(self.epoch.elapsed());

            match step {
                Step::Wait(None) => self.wake.notified().await,

                Step::Wait(Some(left)) => {
                    // Elapsing just means the reload is due: the slot decides on the next turn.
                    let _ = timeout(left, self.wake.notified()).await;
                }

                step => return step,
            }
        }
    }

    /// Stops the driver at once, dropping a pending reload. Returns whether this call closed
    /// the inbox, so shutdown work runs once.
    pub(crate) fn close(&self) -> bool {
        let mut slot = lock(&self.slot);
        let was_open = !slot.is_closed();

        slot.close();
        drop(slot);
        self.wake.notify_one();

        was_open
    }

    /// Asks the driver to re-read the hints and re-arm.
    pub(crate) fn request_rearm(&self) -> bool {
        let accepted = lock(&self.slot).request_rearm();

        self.wake.notify_one();

        accepted
    }

    /// Refuses new requests but lets the pending reload run, then the driver stops.
    #[cfg(test)]
    pub(crate) fn finish(&self) {
        lock(&self.slot).finish();
        self.wake.notify_one();
    }
}

impl Inbox for AsyncInbox {
    fn request(&self, cause: ReloadCause, debounce: Duration) -> bool {
        let accepted = lock(&self.slot).push(cause, self.epoch.elapsed(), debounce);

        self.wake.notify_one();

        accepted
    }

    fn rearm(&self) -> bool {
        self.request_rearm()
    }

    fn is_closed(&self) -> bool {
        lock(&self.slot).is_closed()
    }
}
