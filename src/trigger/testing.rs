//! Fixtures shared by the driver tests: a probing target, a recording watcher and a trigger the
//! test fires by hand.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::registry::lock;
use super::{
    AsyncReloadTarget, ReloadCause, ReloadRequests, ReloadSummary, ReloadTarget, Trigger,
    TriggerError, WatchHint, Watcher,
};

/// How long a test waits for something that should happen at once.
pub(crate) const PATIENCE: Duration = Duration::from_secs(10);

/// Polls `condition` until it holds, failing the test after [`PATIENCE`].
pub(crate) fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;

    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");

        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A hint for a file named `name`.
pub(crate) fn file(name: &str) -> WatchHint {
    WatchHint::File(name.into())
}

#[derive(Default)]
struct ProbeState {
    attempts: usize,
    committed: usize,
    causes: Vec<ReloadCause>,
    panic_first: bool,
    fail_first: bool,
    fail_always: bool,
    hints: Vec<WatchHint>,
    hints_after_reload: Option<Vec<WatchHint>>,
    gate: Option<bool>,
}

/// What a probing target saw, shared with the test that owns it.
#[derive(Default)]
pub(crate) struct Probe {
    state: Mutex<ProbeState>,
    changed: Condvar,
}

impl Probe {
    pub(crate) fn new() -> Arc<Self> {
        Arc::default()
    }

    pub(crate) fn panic_on_first_reload(&self) {
        lock(&self.state).panic_first = true;
    }

    pub(crate) fn fail_on_first_reload(&self) {
        lock(&self.state).fail_first = true;
    }

    pub(crate) fn fail_every_reload(&self) {
        lock(&self.state).fail_always = true;
    }

    pub(crate) fn set_hints(&self, hints: Vec<WatchHint>) {
        lock(&self.state).hints = hints;
    }

    /// The next reload attempt, whatever its outcome, changes the hints to these.
    pub(crate) fn set_hints_after_reload(&self, hints: Vec<WatchHint>) {
        lock(&self.state).hints_after_reload = Some(hints);
    }

    /// Makes reloads block until [`open_gate`](Self::open_gate).
    pub(crate) fn close_gate(&self) {
        lock(&self.state).gate = Some(false);
    }

    pub(crate) fn open_gate(&self) {
        lock(&self.state).gate = Some(true);
        self.changed.notify_all();
    }

    pub(crate) fn attempts(&self) -> usize {
        lock(&self.state).attempts
    }

    pub(crate) fn committed(&self) -> usize {
        lock(&self.state).committed
    }

    /// The cause of each committed reload.
    pub(crate) fn causes(&self) -> Vec<ReloadCause> {
        lock(&self.state).causes.clone()
    }

    /// Blocks until at least `attempts` reloads have started.
    pub(crate) fn wait_for_attempts(&self, attempts: usize) {
        self.wait_for(&format!("{attempts} reload attempts"), |state| {
            state.attempts >= attempts
        });
    }

    /// Blocks until at least `committed` reloads have committed.
    pub(crate) fn wait_for_committed(&self, committed: usize) {
        self.wait_for(&format!("{committed} committed reloads"), |state| {
            state.committed >= committed
        });
    }

    fn wait_for(&self, what: &str, condition: impl Fn(&ProbeState) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        let mut state = lock(&self.state);

        while !condition(&state) {
            let left = deadline.saturating_duration_since(Instant::now());

            assert!(!left.is_zero(), "timed out waiting for {what}");

            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    fn run(&self, cause: ReloadCause) -> Result<ReloadSummary, String> {
        let mut state = lock(&self.state);

        state.attempts += 1;
        self.changed.notify_all();

        while state.gate == Some(false) {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }

        if let Some(hints) = state.hints_after_reload.take() {
            state.hints = hints;
        }

        if std::mem::take(&mut state.panic_first) {
            drop(state);

            panic!("reload panicked");
        }

        if std::mem::take(&mut state.fail_first) || state.fail_always {
            self.changed.notify_all();

            return Err("reload failed".into());
        }

        state.committed += 1;
        state.causes.push(cause);

        let summary = ReloadSummary {
            generation: state.committed as u64,
            changed: 0,
        };

        self.changed.notify_all();

        Ok(summary)
    }
}

/// A target over a [`Probe`], usable as a sync or an async target.
#[derive(Clone)]
pub(crate) struct ProbeTarget(pub(crate) Arc<Probe>);

impl ReloadTarget for ProbeTarget {
    type Error = String;

    fn watch_hints(&self) -> Vec<WatchHint> {
        lock(&self.0.state).hints.clone()
    }

    fn trigger_reload(&self, cause: ReloadCause) -> Result<ReloadSummary, String> {
        self.0.run(cause)
    }
}

impl AsyncReloadTarget for ProbeTarget {
    type Error = String;

    fn watch_hints(&self) -> Vec<WatchHint> {
        lock(&self.0.state).hints.clone()
    }

    async fn trigger_reload(&self, cause: ReloadCause) -> Result<ReloadSummary, String> {
        self.0.run(cause)
    }
}

#[derive(Default)]
struct HookLog {
    requests: Option<ReloadRequests>,
    starts: usize,
    stops: usize,
    arms: Vec<Vec<WatchHint>>,
}

/// A trigger and watcher that records its calls and requests reloads when the test says so.
#[derive(Clone, Default)]
pub(crate) struct Hook {
    log: Arc<Mutex<HookLog>>,
    cause: Option<ReloadCause>,
    fail_start: bool,
}

impl Hook {
    /// A hook whose requests carry `cause`.
    pub(crate) fn with_cause(cause: ReloadCause) -> Self {
        Self {
            cause: Some(cause),
            ..Self::default()
        }
    }

    /// A hook whose `start` fails.
    pub(crate) fn failing() -> Self {
        Self {
            fail_start: true,
            ..Self::default()
        }
    }

    /// Requests `times` reloads and returns whether the last was accepted.
    pub(crate) fn fire(&self, times: usize) -> bool {
        let requests = lock(&self.log)
            .requests
            .clone()
            .expect("the hook was started");
        let cause = self.cause.unwrap_or(ReloadCause::Requested);

        (0..times).fold(false, |_, _| requests.request(cause))
    }

    /// Asks the driver to re-arm without a reload.
    pub(crate) fn fire_rearm(&self) -> bool {
        lock(&self.log)
            .requests
            .clone()
            .expect("the hook was started")
            .rearm()
    }

    pub(crate) fn starts(&self) -> usize {
        lock(&self.log).starts
    }

    pub(crate) fn stops(&self) -> usize {
        lock(&self.log).stops
    }

    pub(crate) fn arms(&self) -> Vec<Vec<WatchHint>> {
        lock(&self.log).arms.clone()
    }
}

impl Trigger for Hook {
    fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError> {
        if self.fail_start {
            return Err(TriggerError::Other("start failed".into()));
        }

        let mut log = lock(&self.log);

        log.requests = Some(requests);
        log.starts += 1;

        Ok(())
    }

    fn stop(&mut self) {
        lock(&self.log).stops += 1;
    }
}

impl Watcher for Hook {
    fn arm(&mut self, hints: &[WatchHint]) -> Result<(), TriggerError> {
        lock(&self.log).arms.push(hints.to_vec());

        Ok(())
    }
}
