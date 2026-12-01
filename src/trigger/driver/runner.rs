//! Running a synchronous target with panic isolation.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use super::super::{ReloadCause, ReloadTarget, WatchHint, report};

/// A target erased from its error type, as the driver thread runs it.
pub(crate) trait Runner: Send + Sync {
    /// Runs one reload and logs its outcome. Returns whether it finished, committed or
    /// failed; a panic is `false`.
    fn reload(&self, cause: ReloadCause, coalesced: u32) -> bool;

    /// The target's hints, or `None` when it panicked reading them.
    fn hints(&self) -> Option<Vec<WatchHint>>;
}

/// Runs a [`ReloadTarget`] on the calling thread, containing its panics.
pub(crate) struct Blocking<T>(pub(crate) Arc<T>);

impl<T: ReloadTarget> Runner for Blocking<T> {
    fn reload(&self, cause: ReloadCause, coalesced: u32) -> bool {
        match catch_unwind(AssertUnwindSafe(|| self.0.trigger_reload(cause))) {
            Ok(Ok(summary)) => {
                report::reloaded(cause, summary, coalesced);

                true
            }

            Ok(Err(error)) => {
                report::failed(cause, &error);

                true
            }

            Err(_) => {
                report::panicked(cause);

                false
            }
        }
    }

    fn hints(&self) -> Option<Vec<WatchHint>> {
        catch_unwind(AssertUnwindSafe(|| self.0.watch_hints())).ok()
    }
}
