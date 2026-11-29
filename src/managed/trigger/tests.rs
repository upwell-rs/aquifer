use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use super::{
    ReloadCause, ReloadOutcome, ReloadSummary, ReloadTarget, reload_once, stop_reload_triggers,
};

struct ActiveTask(Arc<AtomicUsize>);

impl Drop for ActiveTask {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn stopping_triggers_waits_until_every_task_has_dropped() {
    let active = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();

    for _ in 0..4 {
        let active = Arc::clone(&active);

        handles.push(tokio::spawn(async move {
            active.fetch_add(1, Ordering::SeqCst);
            let _active = ActiveTask(Arc::clone(&active));

            std::future::pending::<()>().await;
        }));
    }

    while active.load(Ordering::SeqCst) != 4 {
        tokio::task::yield_now().await;
    }

    stop_reload_triggers(handles).await;

    assert_eq!(active.load(Ordering::SeqCst), 0, "no trigger task lingers");
}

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
