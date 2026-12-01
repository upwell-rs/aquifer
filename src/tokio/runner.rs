//! Running a target on tokio, each reload in its own task so a panic is a `JoinError`.

use std::fmt::Display;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::Arc;

use ::tokio::task::JoinError;

use crate::trigger::report;
use crate::{AsyncReloadTarget, ReloadCause, ReloadSummary, ReloadTarget, WatchHint};

/// A boxed future, so the runner can be erased from its target type.
pub(crate) type Reload<'a> = Pin<Box<dyn Future<Output = bool> + Send + 'a>>;

/// A target erased from its error type, as the driver task runs it.
pub(crate) trait Runner: Send + Sync {
    /// Runs one reload and logs its outcome. Resolves to whether it finished, committed or
    /// failed; a panic or a cancelled task is `false`.
    fn reload(&self, cause: ReloadCause, coalesced: u32) -> Reload<'_>;

    /// The target's hints, or `None` when it panicked reading them.
    fn hints(&self) -> Option<Vec<WatchHint>>;
}

/// Runs a synchronous target on the blocking pool, so its file reads never stall a worker.
pub(crate) struct Blocking<T>(pub(crate) Arc<T>);

impl<T: ReloadTarget> Runner for Blocking<T> {
    fn reload(&self, cause: ReloadCause, coalesced: u32) -> Reload<'_> {
        let target = Arc::clone(&self.0);

        Box::pin(async move {
            let joined = ::tokio::task::spawn_blocking(move || target.trigger_reload(cause)).await;

            finish(cause, coalesced, joined)
        })
    }

    fn hints(&self) -> Option<Vec<WatchHint>> {
        catch_unwind(AssertUnwindSafe(|| self.0.watch_hints())).ok()
    }
}

/// Runs an async target in its own task.
pub(crate) struct Spawned<T>(pub(crate) Arc<T>);

impl<T: AsyncReloadTarget> Runner for Spawned<T> {
    fn reload(&self, cause: ReloadCause, coalesced: u32) -> Reload<'_> {
        let target = Arc::clone(&self.0);

        Box::pin(async move {
            let joined = ::tokio::spawn(async move { target.trigger_reload(cause).await }).await;

            finish(cause, coalesced, joined)
        })
    }

    fn hints(&self) -> Option<Vec<WatchHint>> {
        catch_unwind(AssertUnwindSafe(|| self.0.watch_hints())).ok()
    }
}

/// Logs how a reload task ended. Returns whether the reload finished, committed or failed.
fn finish<E: Display>(
    cause: ReloadCause,
    coalesced: u32,
    joined: Result<Result<ReloadSummary, E>, JoinError>,
) -> bool {
    match joined {
        Ok(Ok(summary)) => {
            report::reloaded(cause, summary, coalesced);

            true
        }

        Ok(Err(error)) => {
            report::failed(cause, &error);

            true
        }

        Err(error) if error.is_panic() => {
            report::panicked(cause);

            false
        }

        Err(_) => {
            report::cancelled(cause);

            false
        }
    }
}
