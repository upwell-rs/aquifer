# Reload triggers and file watching (aquifer#7)

Status: draft, awaiting the owner's approval. This design replaces the shape of draft PR #30.

## Intent

A reload has three parts:

- something asks for it: a file change, `SIGHUP`, a timer, an admin endpoint;
- something decides when to run it: at most one at a time, with bursts coalesced;
- something performs it: aquifer's `Reloader`, or a framework's transactional reload such as
  upwell's `AppRuntime`.

Today all three are fused. `ConfigManager` stores a `ReloadTriggers` record, and one tokio
function reads that record and spawns fixed SIGHUP and `notify` tasks. #30 moved the same shape
into an `aquifer-tokio` crate. The owner rejected that shape and made five decisions, which are
binding here:

1. **No stored record.** `ConfigManager` does not record whether to watch or reload on signals.
   Watching and triggers start when a method is called, and that call returns a handle.
   Stopping or dropping the handle ends them.
2. **Watching stands alone, in synchronous code.** It sits behind the `watch` feature on
   `aquifer`. The watcher works on its own thread and calls the synchronous
   `Reloader::reload()`, with no async runtime.
3. **Pluggable.** Public traits let users supply their own *triggers* (anything that requests a
   reload) and *watchers* (anything that observes the sources). The built-in ones are ordinary
   implementations of those traits.
4. **Tokio is a feature-gated module.** `aquifer::tokio` sits behind a `tokio` feature, and
   `aquifer-tokio` goes away. The core still runs on no runtime unless that feature is on.
5. **Watchers re-arm after each reload attempt,** from the current source set, so a file that
   appears later is watched too.

## Goals

- `let _watching = reloader.watch()?;` watches the committed sources and reloads on change in a
  plain synchronous program. Dropping `_watching` stops it.
- An application adds its own trigger (timer, admin endpoint, remote long-poll) or watcher
  (polling, a remote store) by implementing one trait. That one implementation then works with
  both the synchronous driver and the tokio driver.
- Upwell's async `AppRuntime` reload runs from SIGHUP and file changes through `aquifer::tokio`,
  with the same coalescing, panic isolation and logging as today.
- A burst of requests queues at most one reload. A request that arrives while a reload is
  running causes exactly one more reload, and is never lost.
- A panicking reload never kills the watcher, the trigger, or the driver.
- `watch` and `tokio` each work alone and together. With neither feature, aquifer pulls in no
  runtime and no `notify`.
- The work moves cleanly onto the `watch_hints()` of the sources-and-plans design (#31).

## Non-goals

- A synchronous `SIGHUP` trigger in the first PR. It needs a dependency decision (open question
  1). `aquifer::tokio::Sighup` covers the tokio case.
- Drivers for other runtimes (smol, async-std). The traits allow them, so a third-party crate
  can write one.
- Changing how a reload works (`Reloader::stage` and `commit`), or upwell's hooks.
- Plan and source changes (#31). This design only consumes watch hints.

## Constraints

- **Features only add API.** No feature changes a signature or a behaviour.
- **No new dependency.** `notify` (already optional) backs `watch`. `tokio`, already a
  dependency, becomes optional and backs `tokio`. A sync `SIGHUP` would need approval (open
  question 1).
- The core stays synchronous and runtime-agnostic. The traits and the synchronous driver use only
  `std`.
- **No resolved value in any message.** Errors and logs name causes, generations, counts, paths
  and failure kinds. They never include a value or a panic payload, because a payload can quote
  one.

## Approaches

### 1. Trait shapes for triggers and watchers

- **A. Push through a request handle (recommended).**
  - A trigger receives a cheap, cloneable `ReloadRequests` handle when it starts.
  - It requests reloads from wherever it runs: an OS callback thread, a tokio task, an HTTP
    handler. The handle's `request` never blocks.
  - A trigger is started, and later stopped, by the driver.
  - A watcher is a trigger with one more method, `arm(&[WatchHint])`, which the driver calls
    whenever the set of things to watch changes.

  One implementation works under any driver, because the handle hides whether a condition
  variable or a tokio `Notify` sits behind it.
- **B. Pull: `fn next(&mut self) -> Option<ReloadCause>`, blocking.**
  - The driver runs one thread per trigger.
  - Async drivers need a twin trait (`async fn next`), so every trigger is written twice.
  - Stopping a trigger blocked in `next` needs an interruption mechanism per backend.
  - Re-arming a watcher that is blocked in `next` needs its own synchronization.
- **C. Streams: `Stream<Item = ReloadCause>`.**
  - This is natural for async code. It has no synchronous story at all, though: the watcher
    could not "work in synchronous code".
  - It needs the `futures` crate, and it still needs a separate re-arm channel.

A is the only shape that serves the sync path and the tokio path with one trait. It also keeps
the trait object-safe and small.

### 2. The driver that turns requests into reloads

- **i. One driver per target, with a coalescing request slot (recommended).**
  - Every trigger and watcher feeds one slot.
  - One loop runs reloads, one at a time, with the debounce, panic isolation, logging and
    re-arming.
  - Concurrent reloads never race. (Racing reloads would fail `Stale` and re-stage for
    nothing.)
- **ii. Each trigger calls the target itself.**
  - Coalescing, debounce, panic isolation and logging would be repeated in every trigger.
  - A signal and a file change would race each other.
- **iii. Reload inline on the watcher's callback thread.**
  - This blocks `notify`'s event thread for the whole reload.
  - It ties triggers to the watcher.

### 3. Where watching starts

- **a. A driver builder generic over the target, plus `Reloader::watch()` as a shortcut
  (recommended, my call).**
  - The target is not always a `Reloader`: upwell's is its `AppRuntime`. So the general entry
    point cannot be a method on `Reloader`.
  - The shortcut covers the common synchronous case in one line.
- **b. Methods on `Reloader` only.** This cannot drive a framework target.
- **c. A builder on `ConfigManager`.** This is the rejected stored-record shape under another
  name.

## Design

### Targets

```rust
/// Something a driver reloads synchronously. `Reloader` implements it.
pub trait ReloadTarget: Send + Sync + 'static {
    /// The error a failed reload reports. Its `Display` must not contain config values.
    type Error: fmt::Display + Send + 'static;

    /// What a watcher should observe now. Called at start and after every reload.
    fn watch_hints(&self) -> Vec<WatchHint>;

    /// Runs one complete reload requested by `cause`.
    fn trigger_reload(&self, cause: ReloadCause) -> Result<ReloadSummary, Self::Error>;
}

/// Something a driver reloads asynchronously, such as a framework with async hooks.
pub trait AsyncReloadTarget: Send + Sync + 'static {
    type Error: fmt::Display + Send + 'static;

    fn watch_hints(&self) -> Vec<WatchHint>;

    fn trigger_reload(
        &self,
        cause: ReloadCause,
    ) -> impl Future<Output = Result<ReloadSummary, Self::Error>> + Send;
}

/// What a watcher should observe so that a change triggers a reload. A hint may name something
/// that does not exist yet.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WatchHint {
    /// A file; watchers observe its directory, since editors replace files.
    File(PathBuf),
}

// unchanged: ReloadCause { Requested, Signal, FileWatch } (+ Serialize, as_str, Display),
//            ReloadSummary { generation, changed }
```

- **Two target traits (my call).**
  - Today's `ReloadTarget` is async. The synchronous driver cannot run an arbitrary future
    without a runtime. A future bound to tokio (upwell's hooks) would panic, or hang, on a
    home-made executor.
  - Splitting the traits makes this a compile-time error. The sync driver takes `ReloadTarget`
    only, and the tokio driver takes both.
  - The sync trait takes the plain name because it is the core's.
  - `Reloader` implements only `ReloadTarget`. The tokio driver runs it with `spawn_blocking`,
    so the async trait would give it nothing.
- **No `Clone` bound (my call).** The drivers own the target behind an `Arc`.
- **`sources()` becomes `watch_hints()`.** See [Live swapping and #31](#live-swapping-and-31).

### Requests, triggers and watchers

```rust
/// Asks a running driver for reloads. Cheap to clone, `Send + Sync`, usable from any thread or
/// task, and never blocks.
#[derive(Clone)]
pub struct ReloadRequests { /* Arc<dyn Inbox> (sync or tokio), debounce for this registration */ }

impl ReloadRequests {
    /// Requests a reload. Merges into a pending request if there is one. Returns `false` once
    /// the driver has stopped.
    pub fn request(&self, cause: ReloadCause) -> bool;

    /// Whether the driver has stopped.
    pub fn is_closed(&self) -> bool;
}

/// Anything that requests reloads: a signal, a timer, an admin endpoint.
pub trait Trigger: Send + 'static {
    /// Starts requesting reloads through `requests`. Must return promptly: a trigger that waits
    /// on something runs that wait on its own thread or task.
    fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError>;

    /// Stops requesting reloads. Idempotent. Requests made after the driver stopped are
    /// ignored anyway.
    fn stop(&mut self);
}

/// A trigger that observes the target's sources.
pub trait Watcher: Trigger {
    /// Replaces what is watched with `hints`. Called once after `start`, then after every
    /// reload attempt whose hints changed, and on `DriverHandle::rearm`.
    fn arm(&mut self, hints: &[WatchHint]) -> Result<(), TriggerError>;
}
```

- Both traits are object-safe, and the drivers store them as `Box<dyn Trigger>` and `Box<dyn
  Watcher>`.
- `ReloadRequests` hides the inbox. That is why `NotifyWatcher` works unchanged under the tokio
  driver.
- Custom triggers report `ReloadCause::Requested` (my call). Adding a variant to the
  `#[non_exhaustive]` `ReloadCause` later stays additive.

### Coalescing and debounce

Each driver owns one *inbox*: a slot for the pending request, plus a wake-up signal. The sync
driver uses `Mutex` and `Condvar`; the tokio driver uses `Mutex` and `Notify`.

- **Coalescing.**
  - A `request` while a request is pending merges into it, so a burst leaves one pending reload.
    This keeps the guarantee of #30's `channel(1)` plus `try_send`.
  - A `request` while a reload runs leaves one pending request, so one more reload follows.
    Nothing is lost.
  - The first cause of a burst is the one reported (my call), and the log line adds a
    `coalesced` count.
- **Debounce belongs to the registration (my call).** Each `ReloadRequests` handle carries the
  debounce of the trigger or watcher it was given to.
  - Watchers get the driver's debounce (default 250 ms, as today).
  - Triggers get none, so a `SIGHUP` or an admin request is not delayed by file-watch tuning.
  - A pending request is due at the earliest of its requests' due times. A due time is the
    first request's time plus its debounce; later requests in a burst do not push it back.
    This matches today's behaviour: sleep for the debounce after the first event, then drain.
- **Poisoning.** The inbox lock is never held across user code. A poisoned lock is recovered
  with `PoisonError::into_inner` (my call), since the slot's state stays valid.

### The synchronous driver (always available)

```rust
/// Runs reloads of one target from triggers and watchers, on its own thread.
pub struct ReloadDriver { /* target: Arc<dyn ErasedTarget>, triggers, watchers, debounce */ }

impl ReloadDriver {
    pub fn new(target: impl ReloadTarget) -> Self;
    /// The debounce given to every watcher (default 250 ms).
    pub fn debounce(self, debounce: Duration) -> Self;
    pub fn trigger(self, trigger: impl Trigger) -> Self;
    pub fn watcher(self, watcher: impl Watcher) -> Self;
    /// Spawns the driver thread (`aquifer-reload`), starts every trigger and watcher, and arms
    /// the watchers with the target's current hints. A failure stops what was started and
    /// returns the error.
    pub fn start(self) -> Result<DriverHandle, TriggerError>;
}

/// A running driver. Dropping it stops everything.
#[must_use = "dropping the handle stops the triggers and watchers"]
pub struct DriverHandle { /* … */ }

impl DriverHandle {
    /// A handle for requesting reloads through the driver, so they coalesce with triggered ones.
    pub fn requests(&self) -> ReloadRequests;
    /// Re-reads the target's hints and re-arms the watchers. For commits made outside the
    /// driver.
    pub fn rearm(&self);
    /// Stops every trigger and watcher, then waits until the driver thread has exited. A reload
    /// in progress finishes first.
    pub fn stop(self);
}

impl Drop for DriverHandle {
    /// Stops every trigger and watcher and closes the inbox. Does not wait: the thread exits
    /// after any reload in progress.
    fn drop(&mut self);
}
```

- The driver and the traits are not feature-gated (my call). They need only `std`, and nothing
  runs until `start`. Gating them behind `watch` would force `notify` on someone writing a timer
  trigger.
- **Drop versus stop (my call).** Waiting in `Drop` would block, perhaps forever, behind a hung
  reload. `stop()` is the deterministic boundary, as `stop_reload_triggers` was.
- **The driver loop:**
  1. Wait until a request is due, the inbox closes, or a re-arm is asked for.
  2. Run `trigger_reload` inside `catch_unwind` and log the outcome.
  3. After the attempt, whether it ended in `Ok`, `Err` or a caught panic, read
     `watch_hints()`. If the hints differ from the armed set, `arm` every watcher (also inside
     `catch_unwind`). After an `Ok` only, also queue one follow-up reload.

  The follow-up reload covers the gap between the commit and the new watch. A file written in
  that gap is not missed. A follow-up that changes nothing commits nothing, and it re-arms
  nothing, so the loop ends. After a failure no follow-up is queued, so a broken config cannot
  loop; the next file event reloads as usual.

  Re-arming after a failed attempt (owner's decision, 2026-11-30) lets a later source set
  that includes the hints of the last failed run watch a file that is created afterwards (#31).

### The built-in watcher (`watch` feature)

```rust
#[cfg(feature = "watch")]
pub mod watch {
    /// Watches the target's files with `notify`, from its own event thread.
    pub struct NotifyWatcher { /* … */ }

    impl NotifyWatcher {
        /// The platform's native backend (inotify, FSEvents, ReadDirectoryChangesW, kqueue).
        pub fn new() -> Self;
        /// `notify`'s polling backend, for network file systems and some containers.
        pub fn poll(interval: Duration) -> Self;
    }

    impl Trigger for NotifyWatcher { /* start: create the backend; stop: drop it */ }
    impl Watcher for NotifyWatcher { /* arm: diff and (un)watch directories */ }
}

#[cfg(feature = "watch")]
impl Reloader {
    /// Watches the committed sources and reloads on change, on a background thread:
    /// `ReloadDriver::new(self.clone()).watcher(NotifyWatcher::new()).start()`.
    pub fn watch(&self) -> Result<DriverHandle, TriggerError>;
}
```

- **What is watched.**
  - A `File(path)` hint watches `path`'s directory, non-recursively, as today.
  - When that directory does not exist yet, the watcher watches the nearest ancestor that does
    exist (my call). When the directory is created, the reload that follows re-arms onto it.
    Together with the follow-up reload, this is how a file that appears later in a new
    directory gets watched.
  - An unknown future hint kind falls back to the same nearest-existing-ancestor rule, so a new
    `WatchHint` variant never breaks an older watcher.
- **Re-arming diffs the directory set,** and only adds or removes the watches that changed.
- **Filtering (my call).** An event requests a reload only if one of its paths:
  - is a hinted file,
  - lies on the path to a hinted file that does not exist yet, or
  - has no path at all (a rescan).

  This avoids reloads on unrelated files in a shared directory, such as editor swap files.
  An atomic rename still names the hinted file.
- **Backend errors** are logged at `warn`, and they also request a reload (my call). A `notify`
  error usually means events were dropped, and an extra reload that changes nothing commits
  nothing.
- **Threads.** `notify` calls back on its own thread. The callback only calls `request`, and the
  driver thread performs the reload. With `Reloader::watch()`, no async runtime is involved.

### The tokio module (`tokio` feature)

```rust
#[cfg(feature = "tokio")]
pub mod tokio {
    /// Runs reloads of one target from triggers and watchers on the current tokio runtime.
    pub struct ReloadDriver { /* … */ }

    impl ReloadDriver {
        /// A synchronous target, reloaded with `spawn_blocking`.
        pub fn new(target: impl ReloadTarget) -> Self;
        /// An async target, each reload in its own task.
        pub fn new_async(target: impl AsyncReloadTarget) -> Self;
        pub fn debounce(self, debounce: Duration) -> Self;
        pub fn trigger(self, trigger: impl Trigger) -> Self;
        pub fn watcher(self, watcher: impl Watcher) -> Self;
        /// Spawns the driver task on the current runtime (`TriggerError::NoRuntime` outside one),
        /// starts the triggers and arms the watchers.
        pub fn start(self) -> Result<DriverHandle, TriggerError>;
    }

    #[must_use = "dropping the handle stops the triggers and watchers"]
    pub struct DriverHandle { /* … */ }

    impl DriverHandle {
        pub fn requests(&self) -> ReloadRequests;
        pub fn rearm(&self);
        /// Stops every trigger and watcher, lets a reload in progress finish, and waits until the
        /// driver task has exited.
        pub async fn stop(self);
    }

    impl Drop for DriverHandle { /* stops triggers and watchers, aborts the driver task */ }

    /// Reloads on `SIGHUP`, through tokio's signal handling.
    #[cfg(unix)]
    #[derive(Default)]
    pub struct Sighup { /* … */ }

    #[cfg(unix)]
    impl Sighup {
        pub fn new() -> Self;
    }

    #[cfg(unix)]
    impl Trigger for Sighup { /* start: spawn a task on the current runtime; stop: abort it */ }
}
```

- **The module name.** Inside aquifer, the module `crate::tokio` shadows the crate `tokio`, so
  every use of the crate is written `::tokio::…` (my call; the owner chose the name).
- **Sync and async targets on the tokio driver.**
  - A sync target such as `Reloader` runs on `spawn_blocking`. Its file reads never block a
    runtime worker.
  - An async target such as upwell's `AppRuntime` runs in its own spawned task, as in #30.
  - Both are erased into one internal runner, so `ReloadDriver` has no type parameter.
- **The sync driver cannot run async targets (my call).** An async target needs the `tokio`
  feature, or a third-party driver for another runtime.
- **Stopping.**
  - `stop().await` is graceful (my call). A reload in progress finishes first, so upwell's
    shutdown hooks never run in parallel with a half-run reload hook. #30 aborted instead.
  - `Drop` cannot wait. It aborts the driver task, but the reload task in progress was spawned
    separately and still completes.
- **`Sighup` is gated on `cfg(unix)` (my call).** Naming it on Windows is a compile error, not a
  silently skipped request. Upwell's macro emits it under `#[cfg(unix)]`.
- **The tokio features used** are `rt` (`spawn`, `spawn_blocking`), `signal`, `sync` (`Notify`)
  and `time`.

### Panic isolation

| Where | Sync driver | Tokio driver |
| --- | --- | --- |
| `trigger_reload` | `catch_unwind(AssertUnwindSafe(…))` on the driver thread | its own task (`spawn` / `spawn_blocking`); `JoinError::is_panic` |
| `Watcher::arm` | `catch_unwind` | `catch_unwind` |
| a trigger's own thread or task | the trigger's responsibility; built-in ones only call `request`, which does not panic | same |

- A panic is logged as `configuration reload panicked; driver remains active`, without its
  payload, and the next request reloads again.
- **Why `AssertUnwindSafe` is sound for `Reloader`.** A panicking stage publishes nothing, and
  the state is a lock-free `ArcSwap`. This is the standalone-core design's guarantee. A custom
  target documents its own unwind safety.
- Under `panic = "abort"`, nothing can be isolated, as with #30.

### Errors and logging

```rust
/// Why a driver, trigger or watcher could not start or re-arm.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TriggerError {
    #[error("no async runtime is running")]
    NoRuntime,
    #[error("failed to spawn the reload driver thread")]
    Spawn(#[source] std::io::Error),
    #[error("failed to install the {signal} handler")]
    Signal { signal: &'static str, #[source] source: std::io::Error },
    #[error("the file watcher failed")]
    Watch(#[source] Box<dyn std::error::Error + Send + Sync>),   // notify::Error, boxed: no foreign type in the API
    #[error("the trigger failed")]
    Other(#[source] Box<dyn std::error::Error + Send + Sync>),   // for third-party triggers
}
```

- `TriggerError` joins the error-ownership table. Its owner is the trigger module, and it covers
  starting and re-arming.
- `start` fails loudly (my call). #30 logged and skipped an unsupported request. Under the new
  model the caller asked explicitly, so the caller hears about it.
- A re-arm failure after start has no caller. It is logged at `warn`, and the watcher keeps its
  previous set.
- **Logs** keep #30's messages and fields under target `aquifer`: `cause`, `generation`,
  `changed`, `%error` for a failed reload, and no payload for a panic. They add `coalesced` and,
  for re-arms, `watched` (a count of directories).
- **What never appears.** No log line or error contains a config value. A path appears only as
  the place watched. The rule that `ReloadTarget::Error`'s `Display` must contain no values is
  documented on both target traits.

### Live swapping and #31

The `Reloader` already swaps atomically. The driver adds the missing half: after every reload it
re-reads the hints and re-arms. Hints come from the target, so there is one source of truth: the
committed state.

- **Today, in this PR.**
  - `ReloadTarget::sources() -> Vec<PathBuf>` becomes `watch_hints() -> Vec<WatchHint>`.
    `WatchHint` lands here with its `File` variant only.
  - `Reloader::watch_hints()` maps its committed `State.sources`, the exact data that
    `sources()` returns now, to `WatchHint::File`. Behaviour is identical to watching
    `sources()`.
  - A profile file created later in a watched directory is seen through the directory watch.
    A committed reload that adds a source in a new directory re-arms.
- **With #31's PR 3.**
  - `WatchHint` gains `Dir`. This is additive, because the enum is `#[non_exhaustive]`.
  - `State` gains `watch`, the hints of every requested source, absent ones included.
  - `Reloader::watch_hints()` returns `State.watch` instead of mapping the sources.
  - No trait, driver or watcher signature changes. `NotifyWatcher` adds a `Dir` arm, which
    watches the directory, or its nearest existing ancestor.
  - This supersedes the #7 coordination paragraph in the #31 design. `ReloadTarget` moves to
    `watch_hints()` here, so #31's PR 3 only changes how `Reloader` computes them.

## Features

| Feature | Adds | Dependencies |
| --- | --- | --- |
| *(none)* | `ReloadTarget`, `AsyncReloadTarget`, `ReloadCause`, `ReloadSummary`, `WatchHint`, `ReloadRequests`, `Trigger`, `Watcher`, `ReloadDriver`, `DriverHandle`, `TriggerError` | none new |
| `watch` | `watch::NotifyWatcher`, `Reloader::watch` | `notify` (already optional) |
| `tokio` | `tokio::{ReloadDriver, DriverHandle, Sighup}` | `tokio` with `rt`, `signal`, `sync`, `time` (now optional; `full` is dropped) |

- No item is gated on the two features together (my call).
- `watch` plus `tokio` simply means passing `NotifyWatcher` to `aquifer::tokio::ReloadDriver`.
  Each feature only adds items, so the rule that features only add API holds alone and in
  combination.
- `just features` gains `tokio`. `--all-features` (lint and test) covers the combination.
- Without features, aquifer depends on no runtime and no `notify`. This is stronger than today,
  where `tokio` is an unconditional dependency.

**`AGENTS.md`** (crate boundaries). The line "The core stays synchronous and runtime-agnostic:
tokio and other runtimes belong in a companion crate (aquifer#7)." becomes:

> The core stays synchronous and runtime-agnostic: runtime integrations such as tokio are
> optional, feature-gated modules (`aquifer::tokio`, aquifer#7). Without their feature the crate
> depends on no runtime.

The "Companion crates" examples drop `aquifer-tokio`, and so does the README layout table.

## Migration

| Today (`release/stable-api`) | #30 | After |
| --- | --- | --- |
| `ConfigManager::{reload_on_sighup, watch_config, config_reload_debounce, triggers}`, `ReloadTriggers` | same | **removed**: no stored record |
| `spawn_reload_triggers(target, manager.triggers())` | `aquifer_tokio::spawn_reload_triggers` | `aquifer::tokio::ReloadDriver::new_async(target).debounce(d).trigger(Sighup::new()).watcher(NotifyWatcher::new()).start()?` |
| `stop_reload_triggers(handles).await` | `aquifer_tokio::stop_reload_triggers` | `handle.stop().await` (graceful) or drop |
| `ReloadTarget` (async, `sources() -> Vec<PathBuf>`) | same | `AsyncReloadTarget` (`watch_hints()`); the new sync `ReloadTarget` is what `Reloader` implements |
| `watch` feature: tokio watcher | `aquifer-tokio`'s `watch` | `aquifer`'s `watch`: `NotifyWatcher`, sync, runtime-free; `Reloader::watch()` |
| `tokio` always a dependency | moved to `aquifer-tokio` | optional, behind `tokio` |
| — | `aquifer-tokio` crate | deleted, along with its workspace member, `release-plz.toml` entry, CI note and README rows |

Upwell (#14):

- The app macro stops chaining `.reload_on_sighup()`, `.watch_config()` and
  `.config_reload_debounce(d)` on the manager. It records them in upwell's own app settings,
  because the record belongs to the framework.
- The app starts `aquifer::tokio::ReloadDriver::new_async(runtime.clone())`, adding `Sighup`
  (under `cfg(unix)`) and `NotifyWatcher` per those settings, after startup. It calls
  `handle.stop().await` before `run_shutdown`, in the place where `stop_reload_triggers` is
  called now.
- `impl ReloadTarget for AppRuntime` becomes `impl AsyncReloadTarget for AppRuntime`, with
  `watch_hints()` returning `self.reloader.watch_hints()`.

## Tests

Tests carried over from #30 and today:

- **`a_burst_of_events_queues_one_pending_reload`.** 100 requests on one inbox leave one pending
  reload. It runs against both inboxes.
- **`a_burst_of_events_runs_one_reload` and `a_change_after_a_burst_runs_a_second_reload`.**
  The loop functions take an inbox, a target and a debounce, so each driver's loop is tested
  without threads or signals. The tokio version uses `start_paused`. The sync version runs the
  loop on the test thread with a closed inbox and a zero debounce, and gets the same counts.
- **`a_panicking_reload_is_reported_and_the_next_reload_still_runs`.** It runs on both drivers.
- **`stopping_triggers_waits_until_every_task_has_dropped`.** This becomes "`stop` returns only
  after the driver and every trigger have exited", for both drivers.

New tests:

- **Coalescing and debounce.**
  - A request during an in-flight reload causes exactly one more reload.
  - Triggers are immediate while watchers are debounced. A trigger request due before a
    pending watcher request runs at the trigger's time.
- **Handles.**
  - After the handle drops, `request` returns `false` and the driver thread exits.
  - `stop` calls `Trigger::stop` on everything.
  - A failed `start` stops what it had already started.
- **Re-arming.** With a recording watcher:
  - `arm` gets the initial hints at start;
  - a reload that changes the hints re-arms and queues one follow-up reload;
  - `rearm()` re-arms;
  - unchanged hints do not re-arm.
- **A custom trigger** (a test timer) works under both drivers.
- **`NotifyWatcher`** (tempdir, generous timeout, no retries):
  - an edit reloads;
  - a burst of writes reloads once;
  - an unrelated file in the same directory does not reload;
  - a directory created later, then a file in it, is picked up through the ancestor rule and
    re-arming.
- **`Reloader::watch()` end to end.** A `Live<T>` value changes after a file edit, with no
  runtime in the test.
- **`aquifer::tokio::Sighup`.** On unix, the test sends `SIGHUP` to itself (`kill -HUP <pid>`;
  nextest isolates the process), and a reload runs.
- **A `trybuild` UI test.** The sync `ReloadDriver::new` rejects an `AsyncReloadTarget`, with a
  readable error.
- **Feature matrix.** Each of `watch` and `tokio` builds and tests alone.

## Implementation

One PR reworks #30's branch (`feat/runtime/7/aquifer-tokio`), retitled `feat(reload)!: pluggable
triggers and watching (#7)`. Its commits, in order:

1. Delete `aquifer-tokio`, and remove `ReloadTriggers` and the manager's trigger methods.
2. Add the traits, the inbox and the sync `ReloadDriver` in `src/trigger/`, re-exported at the
   root as today.
3. Add `watch::NotifyWatcher` and `Reloader::watch`.
4. Add `aquifer::tokio`.
5. Update the docs, `AGENTS.md`, the README, `CHANGELOG.md` and `just features`.

Splitting is not worth it: every step changes `ReloadTarget`'s users. If the review gets too
large, the cut is after commit 3, with the tokio module as a second PR. Until that second PR
lands, the release branch would have no tokio driver, so upwell#14 waits for both either way.

## Open questions for the owner

1. **Should synchronous code get a `SIGHUP` trigger, and on what?**
   - *`signal-hook`, behind a `signal` feature (unix).* This is the ecosystem's standard crate.
     It chains with other handlers, and its pipe-based API is async-signal-safe. It is a **new
     dependency** (`signal-hook` plus `signal-hook-registry`, which use the `libc` we already
     have).
   - *Hand-written on `libc`* (already an optional unix dependency for `dirs`). There is no new
     crate, but it needs `unsafe` `sigaction` with a self-pipe. It also silently replaces any
     handler another library installed, which is the problem `signal-hook-registry` exists to
     solve.
   - *None.* `SIGHUP` reloads need the `tokio` feature (`aquifer::tokio::Sighup`). Synchronous
     apps get watching, custom triggers, and `DriverHandle::requests()` for wiring their own
     signal handling.
   - **Recommendation:** none in this PR, since upwell is covered by `aquifer::tokio::Sighup`.
     If a synchronous user needs it, approve `signal-hook` behind `signal` as a follow-up. Avoid
     the hand-written `libc` version.
