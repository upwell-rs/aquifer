# Sources PR 7: `ProfilePlan` behind the `profiles` feature — Implementation Plan

> **For agentic workers:** execute this plan task by task with TDD. Steps use checkbox
> (`- [ ]`) syntax for tracking.

**Goal:** Publish `ProfilePlan`, `Select` and `Selector` behind a new `profiles` feature, with
an environment selector, `Select::first`, `Selector::BaseKey`, `reselect_on_reload` and
`ConfigError::InvalidSelection`, and delete the hidden legacy loaders.

**Architecture:** `src/sources/profile.rs` keeps the plan; a new `profile/select.rs` holds
`Select`, `Selector` and the private `Selected` (a name with its selector key and position).
Round 0 selects (at load, or at every reload with `reselect_on_reload`). With no environment
and no `BaseKey` it pushes the root and the profiles and is done, so a plain selection costs one
round. Otherwise it probes the root, and round 1 checks the environment has a file, reads a
`BaseKey` from the root's own tree, layers the root probes and pushes the profiles.
`SelectionError` lives beside `ConfigError` in `managed`, ungated.

**Tech stack:** Rust 2024, thiserror, nextest. No new dependency.

> **Reworked onto the static format set (owner review of the stack, 2026-12-01).** Read the
> tasks with these substitutions:
>
> - `ProfilePlan<N = Inherit>` holds a `Files<N>` root and is a `Plan<S>` for every run set
>   `S`. Its profiles and environment files are searched like the root: the run's `S` for an
>   `Inherit` root, or the set a `Files::formats::<T>()` root narrows to. `Select` and
>   `Selector` read through `Round<'_, S>`.
> - `Files::request` splits into `files::<S>() -> Vec<File<N::Set<S>>>` (the sources, so the
>   plan can probe the root) and `request::<S>` (pushes them); there is no formats argument.
> - The legacy loaders were generic over the manager's set; their replacement is the builder,
>   with `.formats::<T>()` for a manager of another set than `Enabled`. `PROFILES_KEY` goes
>   with them.
> - #38 trimmed the feature matrix to the format features with none and all of them, so
>   `profiles` joins the non-format features run alone instead of a powerset with the formats.

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md`, sections
"ProfilePlan", "Names", "Errors", "Features", "Migration", "The baseline", and Implementation
PRs item 7.

## Global rules

- `just fmt` then `just check` before the commit.
- The baseline tables do not change; only `tests/baseline/harness.rs` and the suite's cfg.
- No error message names a selected name or a resolved value.
- Tests live in `<module>/tests.rs` (or `tests/mod.rs` with submodules); no `dead_code`
  allowances.

## Tasks

### Task 1: the `profiles` feature and `SelectionError`

**Files:** `Cargo.toml`, `src/sources/mod.rs`, `src/lib.rs`, `src/managed/selection.rs`,
`src/managed/mod.rs`, `src/sources/files.rs`.

- [ ] Add `profiles = []` (off by default) with a comment.
- [ ] Gate `mod profile` and its re-exports on `profiles`; re-export `ProfilePlan`, `Select`
  and `Selector` at the crate root too (the adapter in the spec imports them from there), and
  drop `#[doc(hidden)]`.
- [ ] Add `SelectionError` (`InvalidName { position }`, `NotAList`, `RootFile { position }`,
  `MultipleEnvironments`, `NoFile`, `BaseKeyForEnvironment`; `Copy`, `#[non_exhaustive]`) and
  `ConfigError::InvalidSelection { key, reason }` with the message
  `invalid selection from '{key}': {reason}`. Re-export `SelectionError` at the root.
- [ ] Gate `Files::profile` on `profiles`; split `Files::request` into `files(formats)` (the
  sources) and `request` (pushes them), so the plan can probe the root.

### Task 2: `Select::first`, `Selected` and invalid names

**Files:** `src/sources/profile/select.rs`, `src/sources/profile.rs`, tests.

- [ ] Test (fail first): `first` takes the first non-empty selector; `all` keeps lower
  priority first.
- [ ] Test: an invalid name is `InvalidSelection { key, InvalidName { position } }`, where
  `position` is the entry's index in its selector's list and `key` is the selector's key
  (`<given>` for `Given`); the message contains neither the name nor the value.
- [ ] Implement `Mode::{First, All}`, `Selected { name, key, position }`, and the error.

### Task 3: `Selector::BaseKey`

- [ ] Test: a string key is split and trimmed like `Env`; an array of strings is verbatim
  (TOML, under `toml`); a key in a profile file is ignored; the key stays in the tree;
  another type is `NotAList`; placeholders resolve.
- [ ] Implement: `reads_root()` defers the selection to round 1, which merges the root's
  probes and reads the key from that tree.

### Task 4: the root file as a profile

- [ ] Test: with pattern `"{name}"`, profile `application` is `RootFile { position }`.
- [ ] Implement by comparing `Files::base()`.

### Task 5: environments

- [ ] Test: `environment([Given, Env])` replaces the root's base, with the profiles beside
  it; a missing file is `NoFile`; two names are `MultipleEnvironments`; `BaseKey` is
  `BaseKeyForEnvironment`; an invalid name is `InvalidName`; an exact root keeps its
  extension and format; the selection is frozen on reload.
- [ ] Implement with an internal `"{name}"` pattern over `Files::profile`.

### Task 6: `reselect_on_reload`

- [ ] Test: without it a reload keeps the load's selection (existing test); with it a
  reload selects again, for profiles and the environment.
- [ ] Implement: select at round 0 when `phase == Load || reselect`.

### Task 7: delete the legacy loaders and move their callers

- [ ] Delete `load_in`, `load_in_with_resolvers`, `load_in_explicit`, `load_file`
  (`managed/source/load.rs`) and `load_from`, `load_from_with_resolvers` (`dirs/config.rs`).
- [ ] Move their tests: profile behaviour to `sources/profile/tests`, the rest to
  `ConfigManager::load(Files::…)` or the builder. Gate `managed/discovery/tests.rs` on
  `profiles`.
- [ ] Baseline: `#![cfg(all(feature = "toml", feature = "profiles"))]`, import from the root.
- [ ] Docs: `dirs` module docs, lib docs if they mention the loaders.

### Task 8: feature matrix, CHANGELOG, spec

- [ ] `just features`: powerset of `toml yaml profiles`; CI matrix likewise.
- [ ] CHANGELOG: `profiles` feature (Added); invalid names are `InvalidSelection`
  (Changed); the loaders are removed with their replacements (Removed); fix entries that
  name the loaders.
- [ ] Spec: "As shipped" for item 7.
- [ ] `just fmt`, `just check`, commit, push, draft PR.
