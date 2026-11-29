//! Triggered reloads run in their own task (only built where a trigger exists).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::super::{ReloadCause, ReloadOutcome, ReloadSummary, ReloadTarget, reload_once};

/// A target whose first reload panics and whose later reloads succeed.
#[derive(Clone)]
struct PanicsOnce(Arc<AtomicBool>);

impl ReloadTarget for PanicsOnce {
    type Error = String;

    fn sources(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    async fn trigger_reload(&self, _cause: ReloadCause) -> Result<ReloadSummary, String> {
        if !self.0.swap(true, Ordering::SeqCst) {
            panic!("reload panicked");
        }

        Ok(ReloadSummary {
            generation: 1,
            changed: 0,
        })
    }
}

#[tokio::test]
async fn a_panicking_reload_is_reported_and_the_next_reload_still_runs() {
    let target = PanicsOnce(Arc::new(AtomicBool::new(false)));

    let first = reload_once(&target, ReloadCause::Signal).await;
    let second = reload_once(&target, ReloadCause::Signal).await;

    assert!(matches!(first, ReloadOutcome::Panicked), "first: {first:?}");
    assert!(
        matches!(
            second,
            ReloadOutcome::Reloaded(ReloadSummary { generation: 1, .. })
        ),
        "second: {second:?}"
    );
}
