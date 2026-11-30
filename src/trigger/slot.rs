//! The coalescing request slot both drivers wait on.
//!
//! The slot is plain state; a driver wraps it in a lock and adds its own wake-up (a condition
//! variable, or a tokio `Notify`). Time is a [`Duration`] since the driver started, so each
//! driver brings its own clock, including tokio's paused one.

use std::time::Duration;

use super::ReloadCause;

/// The reload a burst of requests collapsed into.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Pending {
    /// The first request's cause.
    pub(crate) cause: ReloadCause,
    /// When the reload is due: the earliest due time of the burst.
    pub(crate) due: Duration,
    /// How many further requests merged into this one.
    pub(crate) coalesced: u32,
}

/// What a driver does next.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    /// Run this reload.
    Run(Pending),
    /// Re-read the target's hints and re-arm the watchers.
    Rearm,
    /// Nothing is due: wait this long, or until woken when `None`.
    Wait(Option<Duration>),
    /// The slot is closed; stop.
    Stop,
}

/// At most one pending reload, plus the close and re-arm flags.
#[derive(Debug, Default)]
pub(crate) struct Slot {
    pending: Option<Pending>,
    closed: bool,
    drain: bool,
    rearm: bool,
}

impl Slot {
    /// Records a request at `now`, due after `debounce`. Merges into the pending reload, so a
    /// burst leaves one. Returns `false` when the slot is closed.
    pub(crate) fn push(&mut self, cause: ReloadCause, now: Duration, debounce: Duration) -> bool {
        if self.closed {
            return false;
        }

        let due = now + debounce;

        match &mut self.pending {
            Some(pending) => {
                pending.due = pending.due.min(due);
                pending.coalesced = pending.coalesced.saturating_add(1);
            }

            None => {
                self.pending = Some(Pending {
                    cause,
                    due,
                    coalesced: 0,
                });
            }
        }

        true
    }

    /// Closes the slot and drops the pending reload: the driver stops at once.
    pub(crate) fn close(&mut self) {
        self.closed = true;
        self.pending = None;
    }

    /// Closes the slot to new requests but lets a pending reload run first.
    #[cfg(test)]
    pub(crate) fn finish(&mut self) {
        self.closed = true;
        self.drain = true;
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed
    }

    /// Asks the driver to re-read the hints and re-arm. Returns `false` when closed.
    pub(crate) fn request_rearm(&mut self) -> bool {
        if self.closed {
            return false;
        }

        self.rearm = true;

        true
    }

    /// The next step at `now`.
    pub(crate) fn next(&mut self, now: Duration) -> Step {
        if self.closed && !self.drain {
            return Step::Stop;
        }

        if std::mem::take(&mut self.rearm) {
            return Step::Rearm;
        }

        match self.pending {
            Some(pending) if pending.due <= now => {
                self.pending = None;

                Step::Run(pending)
            }

            Some(pending) => Step::Wait(Some(pending.due - now)),
            None if self.closed => Step::Stop,
            None => Step::Wait(None),
        }
    }
}

#[cfg(test)]
mod tests;
