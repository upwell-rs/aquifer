# Sources PR 8: includes as a dependency graph — Implementation Plan

> **For agentic workers:** execute this plan task by task with TDD. Steps use checkbox
> (`- [ ]`) syntax for tracking.

**Goal:** Let every file a `ProfilePlan` loads list other files under an include key, each a
dependency merged below its includer, with cycle rejection, per-group ordering, depth and
count caps, and the key stripped from the merged tree.

**Architecture:** a new private `src/sources/profile/graph.rs` holds the run's `Graph`: one
node per resolved stem (identity by stem path, no canonicalization), each with its candidates
as read, its includes in declaration order, its depth and the file that first included it.
`ProfilePlan` keeps the graph between rounds.

- Round 0 selects. With no environment, no base key and no include key it still pushes the
  root and the profiles and is done (PR 7's fast path). Otherwise it probes the root's and the
  known profiles' candidates.
- Rounds 1 and up record what the last round probed, check the environment's file and read a
  base key (round 1 only), and probe the includes those files list, breadth-first.
- The round in which nothing new is probed orders the layers and layers them with
  `layer_without(probe, key)`. The order is the root's group, then one group per profile,
  each its include closure in depth-first post-order, with a per-group "emitted" set (a
  shared include merges again in a later group, the owner's rule). A node met again on the
  walk's stack is a cycle; every profile group's walk starts with the root on the stack, so
  an include of the root is a cycle too.
- `IncludeError` lives beside `ConfigError` in `managed`, ungated.

**Tech stack:** Rust 2024, thiserror, nextest. No new dependency.

> **Reworked onto the static format set (owner review of the stack, 2026-12-01).** The graph
> holds no format value: `Graph::new`, `head`, `follow` and `add` are generic over the run's
> set `S` and the root's narrowing `N`, and probe `Files<N>::files::<S>()`. `Rules<'_, N>`
> holds the root `Files<N>`, so an include is searched like the root and the profiles: the
> run's set, or the set the root narrows to.

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md`, sections
"Includes: a dependency graph", "Rounds", "Errors", "Tests", Implementation PRs item 8 and
"Issue coverage".

## Global rules

- `just fmt` then `just check` before the commit.
- The baseline tables do not change.
- No error message names a resolved value; include names and origins may appear.
- Tests live in `profile/tests/includes.rs` (and siblings), never inline.

## Tasks

### Task 1: `IncludeError` and `ConfigError::Include`

**Files:** `src/managed/include.rs`, `src/managed/mod.rs`, `src/lib.rs`.

- [ ] Add `IncludeError` (`Missing { name, searched }`, `InvalidName { position }`, `NotAList`,
  `Cycle { chain }`, `TooDeep { limit }`, `TooMany { limit }`; `#[non_exhaustive]`) and
  `ConfigError::Include { origin, reason }`, `'{origin}' {reason}`. The cycle's message lists
  file names joined by `→`.

### Task 2: discovery and order

**Files:** `src/sources/profile/graph.rs`, `src/sources/profile.rs`, tests.

- [ ] Tests (fail first): the worked example's layers; the diamond `c, a, d, b, root`;
  `debug, eu` both including `logging` ends with `level = "info"`; a string include; two
  candidates' lists concatenated; each file read once (a counting format).
- [ ] Implement `includes`, `include_depth`, `Graph::{new, head, record, follow,
  is_growing, order}`.

### Task 3: errors

- [ ] Tests (fail first): a cycle between includes and a cycle through the root, each with its
  chain; a missing include, with the extensions searched; the depth cap (and a raised
  `include_depth`); the count cap; `NotAList`; `InvalidName`; no message holds a value.
- [ ] Implement the checks in `Graph::include`, `check_missing` and `visit`.

### Task 4: the key and watching

- [ ] Tests (fail first): the include key is stripped from the tree but `Round::previous` keeps
  it; absent candidates are watch hints; a failed include keeps its hints; adding an include
  and then its file reloads through the `Reloader`.

### Task 5: docs and delivery

- [ ] CHANGELOG (Added), README's `ProfilePlan` section, the spec's item 8 "As shipped" note
  and Issue-coverage statuses.
- [ ] `just fmt`, `just check`, commit, push, draft PR onto `feat/profiles/4/profile-plan`.
