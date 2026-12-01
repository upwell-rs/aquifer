//! The tokio driver: the same coalescing, isolation and handle guarantees as the synchronous one.

use std::future::Future;
use std::time::{Duration, Instant};

use ::tokio::runtime::Builder;

use super::*;
use crate::WatchHint;
use crate::trigger::testing::{Hook, PATIENCE, Probe, ProbeTarget, file};

const BURST: usize = 100;

/// Runs `future` on a fresh current-thread runtime.
fn run<F: Future>(future: F) -> F::Output {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build a runtime")
        .block_on(future)
}

/// Waits without blocking the runtime thread, failing the test after [`PATIENCE`].
async fn eventually(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;

    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");

        ::tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

fn driver(probe: &Arc<Probe>) -> ReloadDriver {
    ReloadDriver::new(ProbeTarget(Arc::clone(probe))).debounce(Duration::ZERO)
}

#[test]
fn a_burst_of_requests_runs_one_reload() {
    run(async {
        let probe = Probe::new();
        let runner: Arc<dyn Runner> = Arc::new(Blocking(Arc::new(ProbeTarget(Arc::clone(&probe)))));
        let inbox = Arc::new(AsyncInbox::new());
        let registry = Arc::new(Registry::new(Vec::new(), Vec::new()));

        for _ in 0..BURST {
            inbox.request(ReloadCause::FileWatch, Duration::ZERO);
        }

        inbox.finish();
        run_loop(runner, inbox, registry).await;

        assert_eq!(probe.committed(), 1, "{BURST} requests ran one reload");
    });
}

#[test]
fn a_request_after_a_reload_runs_another_reload() {
    run(async {
        let probe = Probe::new();
        let hook = Hook::default();
        let handle = driver(&probe).trigger(hook.clone()).start().expect("start");

        hook.fire(1);
        eventually("the first reload", || probe.committed() == 1).await;
        hook.fire(1);
        eventually("the second reload", || probe.committed() == 2).await;
        handle.stop().await;

        assert_eq!(probe.committed(), 2);
    });
}

#[test]
fn a_request_during_a_reload_causes_exactly_one_more() {
    run(async {
        let probe = Probe::new();
        let hook = Hook::default();
        let handle = driver(&probe).trigger(hook.clone()).start().expect("start");

        probe.close_gate();
        hook.fire(1);
        eventually("the reload to start", || probe.attempts() == 1).await;
        hook.fire(5);
        probe.open_gate();
        eventually("the second reload", || probe.committed() == 2).await;
        handle.stop().await;

        assert_eq!(probe.committed(), 2, "the six requests ran two reloads");
    });
}

#[test]
fn a_panicking_sync_reload_is_isolated_and_the_next_request_reloads() {
    run(async {
        let probe = Probe::new();
        let hook = Hook::default();
        let handle = driver(&probe).trigger(hook.clone()).start().expect("start");

        probe.panic_on_first_reload();
        hook.fire(1);
        eventually("the panicking reload", || probe.attempts() == 1).await;
        hook.fire(1);
        eventually("the next reload", || probe.committed() == 1).await;
        handle.stop().await;

        assert_eq!(probe.attempts(), 2);
    });
}

#[test]
fn a_panicking_async_reload_is_isolated_and_the_next_request_reloads() {
    run(async {
        let probe = Probe::new();
        let hook = Hook::default();
        let handle = ReloadDriver::new_async(ProbeTarget(Arc::clone(&probe)))
            .trigger(hook.clone())
            .start()
            .expect("start");

        probe.panic_on_first_reload();
        hook.fire(1);
        eventually("the panicking reload", || probe.attempts() == 1).await;
        hook.fire(1);
        eventually("the next reload", || probe.committed() == 1).await;
        handle.stop().await;

        assert_eq!(probe.attempts(), 2);
    });
}

#[test]
fn a_trigger_runs_at_once_while_a_watcher_waits_out_its_debounce() {
    run(async {
        let probe = Probe::new();
        let watcher = Hook::with_cause(ReloadCause::FileWatch);
        let trigger = Hook::default();
        let handle = ReloadDriver::new_async(ProbeTarget(Arc::clone(&probe)))
            .debounce(Duration::from_secs(3600))
            .watcher(watcher.clone())
            .trigger(trigger.clone())
            .start()
            .expect("start");

        watcher.fire(1);
        trigger.fire(1);
        eventually("the reload", || probe.committed() == 1).await;
        handle.stop().await;

        assert_eq!(probe.causes(), [ReloadCause::FileWatch]);
    });
}

#[test]
fn stop_stops_everything_and_returns_after_the_task_exited() {
    run(async {
        let probe = Probe::new();
        let trigger = Hook::default();
        let watcher = Hook::default();
        let handle = driver(&probe)
            .trigger(trigger.clone())
            .watcher(watcher.clone())
            .start()
            .expect("start");

        handle.stop().await;

        assert_eq!((trigger.stops(), watcher.stops()), (1, 1));
        assert_eq!(Arc::strong_count(&probe), 1, "the driver task has exited");
    });
}

#[test]
fn dropping_the_handle_closes_the_inbox_and_aborts_the_task() {
    run(async {
        let probe = Probe::new();
        let hook = Hook::default();
        let handle = driver(&probe).trigger(hook.clone()).start().expect("start");
        let requests = handle.requests();

        drop(handle);

        assert!(requests.is_closed());
        assert!(!requests.request(ReloadCause::Requested));
        assert_eq!(hook.stops(), 1);
        eventually("the driver task to be dropped", || {
            Arc::strong_count(&probe) == 1
        })
        .await;
    });
}

#[test]
fn starting_outside_a_runtime_fails_with_no_runtime() {
    let probe = Probe::new();

    let result = driver(&probe).start();

    assert!(matches!(result, Err(TriggerError::NoRuntime)));
}

#[test]
fn a_failed_start_stops_what_it_had_started() {
    run(async {
        let probe = Probe::new();
        let started = Hook::default();

        let result = driver(&probe)
            .trigger(started.clone())
            .trigger(Hook::failing())
            .start();

        assert!(matches!(result, Err(TriggerError::Other(_))));
        assert_eq!((started.starts(), started.stops()), (1, 1));
    });
}

#[test]
fn a_reload_that_changes_the_hints_re_arms_and_queues_one_follow_up() {
    run(async {
        let probe = Probe::new();
        let watcher = Hook::default();

        probe.set_hints(vec![file("a.toml")]);
        probe.set_hints_after_reload(vec![file("a.toml"), file("b.toml")]);

        let handle = driver(&probe)
            .watcher(watcher.clone())
            .start()
            .expect("start");

        watcher.fire(1);
        eventually("the follow-up reload", || probe.committed() == 2).await;
        handle.stop().await;

        assert_eq!(probe.committed(), 2, "one reload and one follow-up");
        assert_eq!(
            watcher.arms(),
            [vec![file("a.toml")], vec![file("a.toml"), file("b.toml")]]
        );
    });
}

#[test]
fn rearm_re_reads_the_hints_and_re_arms() {
    run(async {
        let probe = Probe::new();
        let watcher = Hook::default();
        let handle = driver(&probe)
            .watcher(watcher.clone())
            .start()
            .expect("start");

        probe.set_hints(vec![file("c.toml")]);
        handle.rearm();
        eventually("the watcher to be re-armed", || watcher.arms().len() == 2).await;
        handle.stop().await;

        assert_eq!(watcher.arms()[1], [file("c.toml")]);
    });
}

#[cfg(unix)]
#[test]
fn sighup_requests_a_reload() {
    use std::process::Command;

    use super::super::Sighup;

    run(async {
        let probe = Probe::new();
        let handle = driver(&probe)
            .trigger(Sighup::new())
            .start()
            .expect("start");

        let status = Command::new("kill")
            .arg("-HUP")
            .arg(std::process::id().to_string())
            .status()
            .expect("run kill");

        assert!(status.success());
        eventually("the signal reload", || probe.committed() == 1).await;
        handle.stop().await;

        assert_eq!(probe.causes(), [ReloadCause::Signal]);
    });
}

#[test]
fn a_rearm_request_re_arms_without_a_reload() {
    run(async {
        let probe = Probe::new();
        let watcher = Hook::default();
        let handle = driver(&probe)
            .watcher(watcher.clone())
            .start()
            .expect("start");

        assert!(watcher.fire_rearm());
        eventually("the watcher to be re-armed", || watcher.arms().len() == 2).await;

        let requests = handle.requests();

        handle.stop().await;

        assert_eq!(probe.attempts(), 0, "no reload ran");
        assert!(!requests.rearm(), "a stopped driver refuses");
    });
}

/// Long enough for a follow-up reload that should not run to have run.
const SETTLE: Duration = Duration::from_millis(300);

/// A driver watching `a.toml`, whose first reload `break_reload` breaks and leaves the hints
/// at `after`. Fires one event, waits for `attempts` reloads, then lets any extra one run.
fn after_a_broken_reload(
    break_reload: fn(&Probe),
    after: Vec<WatchHint>,
    attempts: usize,
) -> (Arc<Probe>, Hook) {
    run(async {
        let probe = Probe::new();
        let watcher = Hook::default();

        probe.set_hints(vec![file("a.toml")]);
        probe.set_hints_after_reload(after);
        break_reload(&probe);

        let handle = driver(&probe)
            .watcher(watcher.clone())
            .start()
            .expect("start");

        watcher.fire(1);
        eventually("the reload attempts", || probe.attempts() >= attempts).await;
        ::tokio::time::sleep(SETTLE).await;
        handle.stop().await;

        (probe, watcher)
    })
}

#[test]
fn a_failed_reload_with_new_hints_re_arms_and_follows_up_once() {
    let new = vec![file("a.toml"), file("b.toml")];

    let (probe, watcher) = after_a_broken_reload(Probe::fail_on_first_reload, new.clone(), 2);

    assert_eq!(
        watcher.arms(),
        [vec![file("a.toml")], new],
        "armed with the new hints"
    );
    assert_eq!(probe.attempts(), 2, "the failure and one follow-up");
    assert_eq!(probe.committed(), 1, "the follow-up committed");
}

#[test]
fn a_failed_reload_with_unchanged_hints_re_arms_without_a_follow_up() {
    let (probe, watcher) = after_a_broken_reload(Probe::fail_every_reload, vec![file("a.toml")], 1);

    assert_eq!(watcher.arms().len(), 1, "only the initial arm");
    assert_eq!(
        probe.attempts(),
        1,
        "no follow-up when the hints did not change"
    );
}

#[test]
fn a_failed_follow_up_with_unchanged_hints_does_not_loop() {
    let new = vec![file("a.toml"), file("b.toml")];

    let (probe, watcher) = after_a_broken_reload(Probe::fail_every_reload, new, 2);

    assert_eq!(
        watcher.arms().len(),
        2,
        "re-armed once, by the first failure"
    );
    assert_eq!(probe.attempts(), 2, "one follow-up, then nothing");
    assert_eq!(probe.committed(), 0);
}

#[test]
fn a_panicking_reload_re_arms_without_a_follow_up() {
    let new = vec![file("a.toml"), file("b.toml")];

    let (probe, watcher) = after_a_broken_reload(Probe::panic_on_first_reload, new.clone(), 1);

    assert_eq!(watcher.arms()[1], new, "armed with the new hints");
    assert_eq!(probe.attempts(), 1, "no follow-up reload after a panic");
    assert_eq!(probe.committed(), 0);
}
