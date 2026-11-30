# Reload origins and watch hints from plans (sources PR 6 of 8) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A reloader watches what its plan looked at, not only the files it merged:

- every requested source's hint, present or not, deduplicated;
- what a plan watches itself, through `Requests::watch`;
- and the hints of the last failed reload, until the next success clears them.

`ConfigManager::sources()` and `Reloader::sources()` report `Origin`s.

**Architecture:**

- **Sources and the engine.**
  - `WatchHint` gains `Dir`.
  - `Source` gains `watch() -> Option<WatchHint>` (default `None`). `File` returns its path,
    present or not, and `Arc<S>` forwards it.
  - `Requests::watch(hint)` records a hint beside the queue.
  - The engine records hints in `Layers`, deduplicated in first-seen order:
    - each round's `Requests::watch` hints first, then each read's `Source::watch` before the
      read.
    - `Run` gains `watch`.
    - `run` fails with a crate-private `Failed { error, watch }`, which carries the hints
      recorded up to the failure. `From<Failed> for ConfigError` keeps the load path a plain
      `?`.
- **The manager.**
  - `Discovered` carries `sources: Vec<Origin>` and `watch`.
  - The manager stores both, and `sources() -> &[Origin]` and `watch_hints() -> &[WatchHint]`
    expose them.
  - `reread` returns `Failed` so a reload sees a failed run's hints.
- **The reloader.**
  - `State.sources: Arc<[Origin]>` and `State.watch: Arc<[WatchHint]>`.
  - `Shared.failed: ArcSwap<Vec<WatchHint>>` holds the last failed reload's hints.
    - A stage that fails stores them: on a load failure, the hints the run reached; on a
      binding failure, the run's hints.
    - Any commit that returns `Ok` clears them.
  - `Reloader::sources() -> Vec<Origin>`, and the inherent `Reloader::watch_hints()` returns
    the committed hints, then the failed ones not already present. `ReloadTarget::watch_hints`
    delegates to it, so #7's signature is unchanged.
- **The watcher.** `NotifyWatcher`'s filter destructures `WatchHint::File` irrefutably, which
  stops compiling once `Dir` exists, so it gains a `Dir` arm:
  - `watch_dirs` watches the directory itself, or its nearest existing ancestor.
  - `Filter` matches any non-access event naming a direct child of the directory.
  - The directory and its ancestors join `present` or `missing`, like a file's directories.

**Tech Stack:** Rust 2024, MSRV 1.91; no new dependency (`arc-swap` is already one).

> **Reworked onto the static format set (owner review of the stack, 2026-12-01).** The
> engine, the manager and the reloader carry the format set as a type, so read the text above
> and below with these substitutions:
>
> - `run::<S, P: Plan<S>>(plan, phase, resolvers) -> Result<Run<P>, Failed>`: no formats
>   argument; the set is `S`. `discovery::read::<S, P>` likewise.
> - `ConfigManager<S>` keeps a `BoxedPlan<S>` beside `sources` and `watch`, and `reread` runs
>   it with `S`.
> - `Reloader<S = Enabled>`, `Shared<S>` and `StagedReload<S>` keep the manager's `S`, so a
>   reload re-runs the plan with the set the manager was loaded with. Staging a binding needs
>   only the resolver chain, so bindings stay independent of `S`.

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md` (Sources and origins,
Plans and rounds, The manager boundary, Reload, Migration, The baseline, Implementation PRs
item 6). Triggers spec: `docs/superpowers/specs/2026-11-30-triggers-and-watching-design.md`
(Live swapping and #31).

## Global Constraints

- #7's `ReloadTarget::watch_hints()` and `AsyncReloadTarget::watch_hints()` signatures are
  unchanged.
- `StagedReload::is_empty` still compares only the root and the sources. Failed hints never
  count toward `is_empty` or a commit.
- The baseline tables are unchanged. Only `tests/baseline/harness.rs` changes: `Reload::sources`
  maps `Origin::path()` to file names.
- No error message contains a resolved value.
- Tests in `<module>/tests.rs`; `src/reload/tests.rs` is already 502 lines, so the reloader's
  hint tests go in a new `src/reload/reloader/tests.rs`, over the test-only `Lines` format (no
  `toml` gate).

## Rulings

1. **Plan hints sit beside the queue, not in it.** `Requests::len`, which `Chain` uses to tell
   whether the first plan requested something, counts reads and layers only. A plan that only
   watches therefore does not delay the second plan by a round. A round's `watch` hints are
   recorded before its reads, since the plan looked at them during the round.
2. **What a failed run reports:**
   - every hint recorded before the failure;
   - the failing source's own hint, recorded before its read, so a missing required file is
     watched;
   - the `watch` hints of a round whose `round` returned an error.
   - Not reported: the hints of requests queued after the failing one, which were never handled.
3. **Every failed stage is a failed reload.**
   - A binding failure follows a successful run, so it stores that run's hints too: a new
     include whose value fails to bind is watched until it is fixed.
   - `Stale` is not a failure of the reload (`reload` stages again), so it neither stores nor
     clears.
   - Any `Ok` commit, empty ones included, clears the failed hints.
4. **An empty commit adopts changed hints.** When the root and the sources are unchanged but the
   hints differ (a plan now requests an absent candidate it did not before), the empty commit
   swaps in the new hints. It keeps the generation and publishes nothing, and it is `Stale`
   under the same rule as today. Otherwise the new candidate would go unwatched until some other
   change committed.
5. **`sources()` lists every merged layer's origin, in merge order.** This includes memory and
   custom origins, and repeats an origin whose probe is layered twice, as the spec's "merged
   layers, in merge order" reads.
6. **Hint order.** Hints are deduplicated in first-seen order. The union lists the committed
   hints first.

## Review Focus

- The failed-run union and the clear-on-success, in both directions (a success after a failure
  clears; a failure after a success adds).
- That failed hints never touch `is_empty`, the generation or the committed state.
- The `Dir` filter: a child event matches, a sibling directory's child does not, and an absent
  directory falls back to its nearest existing ancestor.

### Task 1: Hints from sources and plans, and the engine's record

**Files:** `src/trigger/target.rs`, `src/sources/{source,plan,engine}.rs`,
`src/watch/filter.rs`, `src/watch.rs`; tests in `src/sources/tests/{source.rs,engine/hints.rs}`
and `src/watch/filter/tests.rs`.

- [ ] Tests first, each watched failing:
  - `File::watch` is a `File` hint of its path, present or absent; `Memory` has none; an
    `Arc<File>` forwards it.
  - The engine records an absent optional source's hint, deduplicates a hint requested twice,
    and records `Requests::watch` hints.
  - A run failing on a missing required source reports the hints so far and that source's own.
  - A run whose round fails still reports that round's `watch` hints.
  - A plan that only watches does not delay a chained plan (ruling 1).
  - `Filter`: a child of a hinted directory matches, a child of another does not;
    `watch_dirs` watches the directory, or its nearest existing ancestor while it is absent.
- [ ] Implement `WatchHint::Dir`, `Source::watch`, `Requests::watch`, `Layers` hints, `Run.watch`,
  `Failed`, and the filter's `Dir` arm.

### Task 2: Origins and hints through the manager and the reloader

**Files:** `src/managed/{discovery.rs,source.rs,source/load.rs,builder.rs}`,
`src/reload/{reloader,staged,state}.rs`, `tests/baseline/harness.rs`; tests in
`src/reload/reloader/tests.rs`, plus the existing `sources()` assertions.

- [ ] Tests first, each watched failing:
  - The manager's `sources()` lists origins, an in-memory document included, and
    `watch_hints()` lists absent candidates.
  - `Reloader::watch_hints()` after a failed reload is the committed hints plus the failed
    run's; after a later success it is the committed hints only.
  - A success, then a failure, adds the failed hints; neither changes the generation or
    `is_empty`.
  - A binding failure stores the run's hints.
  - An empty commit adopts changed hints and keeps the generation.
- [ ] Implement the manager fields, `Discovered`, `State`, `StagedReload`, `Shared.failed`, and
  `Reloader::{sources, watch_hints}`; move the harness to `Origin::path()`.
- [ ] CHANGELOG (breaking `sources()`; added `watch_hints`, `Source::watch`, `Requests::watch`,
  `WatchHint::Dir`; failed reloads stay watched), and the design doc's "As shipped" note for
  item 6.
- [ ] `just fmt`, `just check`, commit `feat(reload)!: origins and watch hints from plans (#3, #7)`.
