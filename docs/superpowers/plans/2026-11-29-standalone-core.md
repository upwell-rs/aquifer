# Standalone core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove every `upwell-*` dependency and add a framework-free `Reloader` / `Live<T>`.

**Architecture:** Build the new `src/reload/` module next to the old DI reload path, move the
baseline harness onto it, then delete the upwell-coupled layer and its dependencies.

**Tech Stack:** Rust 2024, arc-swap, serde.

**Spec:** `docs/superpowers/specs/2026-11-29-standalone-core-design.md`

## Global Constraints

- MSRV 1.91; `just check` green with all and default features.
- No `upwell-*` dependency, no `linkme`, no `catch_unwind`, no `Mutex` in the reload path.
- Baseline tables and quirk tests (`tests/baseline/`) pass without edits outside `harness.rs`.

## Review Focus

- Concurrent `commit`s: a stale commit publishes nothing; the winner's values are never
  overwritten by an older generation.
- `bind` racing a `commit`: the new binding must not keep a value from the replaced root.
- A binding whose path is missing but has defaults binds; one without defaults fails `bind`.
- Placeholder-only change (env/resolver value changed, file untouched) marks the binding changed.
- `staged.value::<T>` with the wrong `T` for a path returns `None`, not a panic.

---

### Task 1: `Reloader`, `Live<T>`, `StagedReload`

**Files:** Create `src/reload/{mod.rs,live.rs,staged.rs,tests.rs}`; modify `src/lib.rs`,
`src/managed/source.rs` (expose crate-internal snapshot/reread to the new module).

**Interfaces — Produces:** `Reloader::{new, bind, stage, stage_with, reload,
generation, get, sources}`, `Live<T>::{get, generation}`, `StagedReload::{is_empty, changed,
value, get, commit}`, `Changed { path, type_name }`, `ReloadError { Load, Bind, Stale }`; `Reloader`
implements `ReloadTarget`.

- [ ] Write the reloader tests from the spec's Tests list (`src/reload/tests.rs`); run, see them fail to compile.
- [ ] Implement per the spec's State and concurrency section; run `cargo nextest run --all-features reload::` → PASS.
- [ ] Switch `tests/baseline/harness.rs` `Reload` to `Reloader` + `Live<Tree>`; run `cargo nextest run --test baseline --all-features` → 10 passed.
- [ ] Commit `feat(reload): add a framework-free Reloader with typed Live handles`.

### Task 2: Remove the upwell-coupled layer

**Files:** Delete `src/managed/{handle.rs,store.rs,reload/}`, upwell parts of
`src/condition.rs`, `src/managed/dirs.rs::from_manager`; modify `src/managed/{mod.rs,source.rs}`,
`src/schema/*`, `src/lib.rs`, `Cargo.toml`, `AGENTS.md`, `CHANGELOG.md`.

- [ ] Replace `DescriptorSource`/`ItemSource` with `schema::{SourceLocation, ItemLocation}`.
- [ ] Delete the DI layer and `CONFIG_BINDINGS`; trim `ConfigProperties` to `NAME`/`DEFAULTS`/`SCHEMA`.
- [ ] Drop `upwell-*`, `linkme`, `publish = false`; tracing target `aquifer`.
- [ ] `cargo tree | grep upwell` → empty; `just check` → green.
- [ ] Commit `refactor!: remove the upwell DI layer and dependencies`.
