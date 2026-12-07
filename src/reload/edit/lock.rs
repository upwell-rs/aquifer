//! The reloader's edit lock: the edits of one reloader run one at a time.

use std::sync::{Arc, Condvar, Mutex};

/// Serializes the edits of one reloader and every clone of it.
///
/// An edit holds it from its start until its [`StagedEdit`](super::StagedEdit) is committed,
/// written or dropped, which outlives the call that took it. So it is a flag under a mutex,
/// held through an owned [`EditGuard`], rather than the mutex's own borrowing guard. The mutex
/// is held only to read or flip the flag, never across a panic, so it is never poisoned.
#[derive(Default)]
pub(crate) struct EditLock {
    held: Mutex<bool>,
    released: Condvar,
}

/// The held [`EditLock`], released when dropped.
pub(crate) struct EditGuard(Arc<EditLock>);

impl EditLock {
    /// Waits until no other edit holds the lock, then holds it.
    pub(crate) fn acquire(self: &Arc<Self>) -> EditGuard {
        let held = self.held.lock().expect("the edit lock is never poisoned");
        let mut held = self
            .released
            .wait_while(held, |held| *held)
            .expect("the edit lock is never poisoned");

        *held = true;

        EditGuard(Arc::clone(self))
    }
}

impl Drop for EditGuard {
    fn drop(&mut self) {
        *self.0.held.lock().expect("the edit lock is never poisoned") = false;
        self.0.released.notify_one();
    }
}

#[cfg(test)]
mod tests;
