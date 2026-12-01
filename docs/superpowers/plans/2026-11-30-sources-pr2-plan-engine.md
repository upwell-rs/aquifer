# Private plan engine (sources PR 2 of 8) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Loading runs through a crate-private plan engine (sources, origins, plans, rounds,
probe-then-layer, `MAX_ROUNDS`), and today's `Discovery` becomes one private plan that reads the
same files in the same order. The public API does not change.

**Architecture:** A new crate-private module `crate::sources` holds `Origin`, `Presence`, the
`Source` trait with `File` and `Memory`, the `Plan` trait with `Round`, `Requests`, `Probe`,
`Flow`, `Phase`, `Nothing` and `Single`, and the engine's run loop. `managed::discovery` becomes
the plan `Discovery` (`Nothing`, one `Memory`, or the legacy profile search), which the manager
runs in `Phase::Load` and stores in its final state, and runs again in `Phase::Reload`.

**Tech Stack:** Rust 2024, MSRV 1.91; no new dependency.

> **Reworked onto the static format set (owner review of the stack, 2026-12-01).** The engine
> never holds a runtime list of formats. `Plan<S: FormatSet = Enabled>` takes the set as a type,
> and `Round<'_, S>` carries it, so `plan.round(&round, …)` picks the impl by inference.
> `engine::run::<S, P>(plan, phase, resolvers)` takes no formats argument. `File<S>` is built with
> `File::<S>::by_extension(path)` and parses through `S::parse_by_extension`; `Memory<S>` parses
> with `S::parse_first`. Discovery is `Discovery<S>`, and `request_stem` searches
> `S::extensions()`. The task text below still names `AnyFormat`, `Formats` and
> `File::with_format`; read it with this substitution.

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md` (sections Sources and
origins (#3), Plans and rounds (#3), Layers and precedence, Reload, Errors, Implementation PRs
item 2).

## Global Constraints

- Everything new is crate-private; `src/lib.rs` re-exports nothing new. The public API and every
  public behaviour stay as they are, and the baseline passes unedited.
- No `dead_code` allowances, so every item has a non-test caller in this PR (see Rulings).
- `MAX_ROUNDS = 64`. A plan still at `Continue` after it fails the run.
- A run starts from an empty table. Requests are handled after their round returns, in request
  order; the requests of a `Done` round are still handled.
- `File::read` reads directly; `NotFound` is `Ok(None)`, any other error `ConfigError::Io`, a
  parse failure `ConfigError::Parse { path }`. `Memory` parses at each read and reports
  `<in-memory>` as its path.
- An absent optional source is skipped with a `trace` log; an absent required one fails.
- Merging uses the existing `merge_into` unchanged.
- No error message contains a resolved config value.
- Tests in `<module>/tests.rs` (or `tests/<topic>.rs` past ~400 lines); files near 400 lines split.

## Rulings

- **Live subset.** rustc flags every crate-private item without a non-test caller, default trait
  methods and unconstructed variants included. So PR 2 adds only what the legacy plan, the
  manager or the engine itself call. Each item below moves to the first PR that calls it or makes
  it public (PR 5 for most, PR 6 for hints):
  - `Origin::Custom`; `Source::watch`, `Requests::watch` and the run's watch hints;
  - `File::new` and `Memory::new` over `impl Format` (PR 2 has the crate-private
    `File::with_format` and `Memory::with_format` over `AnyFormat`), `Memory::labelled` and
    `Memory::tree`;
  - `Round::{merged, previous, get}`, `Read`, `Requests::layer_without` and `Chain`.
- **A push is a probe layered at once.** `Requests::push` calls `probe` then `layer`, so pushes
  and probes share one read path and one merge path, and probe-then-layer is live code.
- **Engine-only failures are a private `RunError`** (`Config`, `Missing(Origin)`,
  `RoundLimit { limit }`, `UnknownProbe`), since the public variants arrive in PR 5. The manager
  maps it back:
  - `Config(e)` → `e`;
  - `Missing(origin)` → `ConfigError::Io { path, source: NotFound }`, as today; only the nested
    io message changes, to `entity not found`;
  - `RoundLimit` and `UnknownProbe` cannot happen with the legacy plans, which run at most two
    rounds and layer only their own pushes, so the mapping marks them `unreachable!`.
- **The profile selection moves into the plan.** Round 0 resolves `UPWELL_PROFILES` through
  `Round::resolve` in `Phase::Load` only; the stored plan keeps the result, so a reload reuses it.

## Review Focus

- A reload must not consult the resolver chain for `UPWELL_PROFILES` again: the selection is
  frozen at load. Test in Task 2 with a counting resolver.
- A resolver failure on `UPWELL_PROFILES` is still `ConfigError::Provider { key:
  "UPWELL_PROFILES" }`, raised before any file is read. Test in Task 2.
- An exact file with an unsupported extension or no stem still fails with `UnsupportedFormat`
  before anything is read. Covered by the existing `load_file` tests; rerun in Task 2.
- A probe kept by a plan across runs (the plan's state outlives the run) fails with
  `UnknownProbe`, never layers another run's tree. Test in Task 2.
- An in-memory manager's reload re-parses its text and reports no sources. Baseline
  `a_reload_of_an_in_memory_document_keeps_it`.

---

### Task 1: Origins and sources

**Files:**
- Create: `src/sources/mod.rs`, `src/sources/origin.rs`, `src/sources/source.rs`
- Create: `src/sources/tests/mod.rs`, `src/sources/tests/source.rs`
- Modify: `src/lib.rs` (`mod sources;`), `src/managed/discovery.rs`, `src/managed/source.rs`
  (`from_str`)

**Interfaces:**
- Produces:
  - `pub(crate) enum Origin { File(PathBuf), Memory(Cow<'static, str>) }`, `#[non_exhaustive]`,
    deriving `Clone, Debug, PartialEq, Eq, Hash`; `fn path(&self) -> Option<&Path>`; `Display`
    prints the path or the label.
  - `pub(crate) enum Presence { #[default] Required, Optional }` (`Clone, Copy, Debug, Default,
    PartialEq, Eq`).
  - `pub(crate) trait Source: Send + Sync + 'static { fn origin(&self) -> &Origin; fn read(&self)
    -> Result<Option<ConfigValue>, ConfigError>; fn presence(&self) -> Presence { Required } }`.
  - `File::with_format(path: impl Into<PathBuf>, format: AnyFormat) -> File`,
    `File::by_extension(path: impl Into<PathBuf>, formats: &Formats) -> Result<File,
    ConfigError>`, `File::optional(self) -> File`.
  - `Memory::with_format(format: AnyFormat, text: impl Into<Arc<str>>) -> Memory`, origin
    `Origin::Memory("<in-memory>")`.

- [ ] **Step 1: Write the failing tests** in `src/sources/tests/source.rs`:
  `file_reads_and_parses_its_format`, `file_absent_is_none_whatever_its_presence`,
  `file_parse_failure_reports_its_path`, `file_unreadable_is_io` (a directory as the path),
  `by_extension_picks_the_claiming_format`, `by_extension_without_a_claim_is_unsupported` (no
  extension, unclaimed extension), `optional_changes_only_presence`,
  `memory_parses_at_each_read` and `memory_parse_failure_reports_in_memory`, plus
  `origin_displays_path_or_label` and `origin_path_is_only_for_files`. Test formats come from a
  `test_format!`-style local format (`Copy`, a `fn` parser over `key=value` lines).
- [ ] **Step 2: Run** `cargo nextest run --all-features -E 'test(/sources::/)'`. Expected: fails
  to compile (no `crate::sources`).
- [ ] **Step 3: Implement** the Produces items. `File` keeps only its origin, format and
  presence, and reads its path back from the origin.
- [ ] **Step 4: Make them live.** `Discovered::merge` reads through `File` (`with_format` and
  `optional`, `by_extension` for the exact base) and applies the presence policy itself;
  `ConfigManager::from_str` parses through `Memory::with_format(F::format(0), text).read()`.
- [ ] **Step 5: Run** the sources tests and `just test`. Expected: PASS, baseline green.
- [ ] **Step 6:** `just fmt`, `just check`, commit `refactor(sources): read files and documents as
  sources (#3)`.

### Task 2: Plans, the run loop and `Discovery` as a plan

**Files:**
- Create: `src/sources/plan.rs`, `src/sources/engine.rs`
- Create: `src/sources/tests/engine.rs` (and `tests/plan.rs` if it passes ~400 lines)
- Modify: `src/sources/mod.rs`, `src/managed/discovery.rs`, `src/managed/discovery/tests.rs`
  (new), `src/managed/source.rs`, `src/managed/mod.rs` (`merge_into` to `pub(crate)`)

**Interfaces:**
- Consumes: Task 1's `Origin`, `Source`, `File`, `Memory`.
- Produces:
  - `pub(crate) enum Phase { Load, Reload }`, `pub(crate) enum Flow { Continue, Done }` (both
    `Clone, Copy, Debug, PartialEq, Eq`).
  - `pub(crate) trait Plan: Clone + Send + Sync + 'static { fn round(&mut self, round:
    &Round<'_>, requests: &mut Requests) -> Result<Flow, ConfigError>; }`.
  - `Round<'run>`: `index() -> usize`, `phase() -> Phase`, `formats() -> &Formats`,
    `resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ConfigError>` (a failure is
    `ConfigError::Provider { key }`).
  - `Requests`: `push(&mut self, source: impl Source)`, `probe(&mut self, source: impl Source)
    -> Probe`, `layer(&mut self, probe: Probe)`.
  - `Probe` (`Clone, Copy, Debug, PartialEq, Eq, Hash`) holding a run id and an index.
  - `Nothing` (`Clone, Copy, Default`) and `Single<S>(pub S)` (`Clone`), both `Plan`.
  - `engine::MAX_ROUNDS: usize = 64`; `engine::run<P: Plan>(plan: P, phase: Phase, formats:
    &Formats, resolvers: &ResolverChain) -> Result<Run<P>, RunError>`; `Run<P> { root:
    ConfigValue, origins: Vec<Origin>, plan: P }`; `RunError` as in Rulings.
  - `Discovery` (`Clone`): `Nothing`, `Memory(Single<Memory>)`, `Files(Profiles)`; `impl Plan`.
    `Profiles` searches `Directory(dir)` or `File(path)` with `Selection::Given(names)` or
    `Selection::Ambient(explicit)` (`UPWELL_PROFILES` first, then `explicit`), and keeps the
    selected `profiles`.

Engine algorithm (the tests determine the rest): a run takes a fresh id from a static
`AtomicU64`; each round gets a `Requests` whose next probe index is the run's probe count. After
the round, each request is handled in order: a read appends `(origin, Option<ConfigValue>)` to
the run's probe table (absent and required is `Missing`, absent and optional a `trace` skip); a
layer checks the run id and index (else `UnknownProbe`) and, when the slot holds a tree, merges a
clone and records the origin. `Done` ends the run after its requests; `Continue` at round
`MAX_ROUNDS - 1` is `RoundLimit { limit: MAX_ROUNDS }`.

- [ ] **Step 1: Write the failing engine tests** in `src/sources/tests/engine.rs`, with a counting
  source (`Arc<AtomicUsize>` reads) and an absent source:
  - `pushes_merge_in_request_order` (later wins, origins in merge order);
  - `requests_are_read_after_the_round_returns` (counter still 0 inside the round);
  - `a_done_round_still_handles_its_requests`;
  - `a_plan_still_continuing_after_max_rounds_fails` (`RoundLimit { limit: 64 }`, 64 calls);
  - `round_index_and_phase_reach_the_plan` (indexes `[0, 1, 2]`, `Phase::Reload` passed through);
  - `an_absent_required_source_is_missing` and `an_absent_optional_source_is_skipped`;
  - `a_probe_merges_only_when_layered`, `a_layered_probe_is_not_read_again` (counter 1),
    `a_probe_layered_twice_is_two_layers`, `a_probe_from_another_run_is_unknown`;
  - `resolve_reads_the_chain` and `resolve_failure_is_a_provider_error`;
  - `nothing_merges_nothing` and `single_pushes_its_source_once_per_run`.
- [ ] **Step 2: Run** them. Expected: fails to compile.
- [ ] **Step 3: Implement** `plan.rs` and `engine.rs`.
- [ ] **Step 4: Run** the engine tests. Expected: PASS.
- [ ] **Step 5: Write the failing discovery tests** in `src/managed/discovery/tests.rs`:
  `a_reload_keeps_the_load_selection` (a counting resolver is called once across a load and a
  reread, and the reread still reads the selected profile file) and
  `ambient_selection_failure_reads_no_file` (a failing resolver gives `Provider { key:
  "UPWELL_PROFILES" }`).
- [ ] **Step 6: Run** them. Expected: FAIL (the manager resolves outside the plan).
- [ ] **Step 7: Make `Discovery` a plan and run it.** Round 0 selects in `Phase::Load` (else keeps
  `profiles`), pushes the root candidates (each extension of `application`, all optional; or the
  required exact file via `by_extension`), and returns `Continue` only when profiles remain.
  Round 1 pushes each profile's candidates (`application-<p>` per extension, or the optional
  `<stem>-<p>.<ext>` sibling) and returns `Done`. The manager runs it with `Phase::Load` and
  stores `run.plan`; `reread` runs a clone with `Phase::Reload`; `empty()` stores
  `Discovery::Nothing` without a run; `from_str` runs `Single(Memory)`; `resolve_profiles` and
  `Discovered::merge` go. `Discovered.sources` are the origins' paths.
- [ ] **Step 8: Run** `just test`. Expected: PASS, baseline green.
- [ ] **Step 9:** `just fmt`, `just check`, commit `refactor(sources): a private plan engine (#3)`.
