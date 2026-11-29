# Regression baseline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Table-driven integration tests pinning load precedence, required/optional sources and reload equivalence.

**Architecture:** `tests/baseline/main.rs` declares `harness`, `precedence`, `sources`, `reload`. Only `harness` names `ConfigManager`/`ConfigReloader`.

**Tech Stack:** Rust, nextest, tempfile, serde.

**Spec:** `docs/superpowers/specs/2026-11-29-regression-baseline-design.md`

## Global Constraints

- No production code changes; tests pin current behaviour, including quirks.
- No process-environment mutation; profiles via `MapResolver`.
- YAML rows compile only with `feature = "yaml"`; `just test` runs both feature sets.

## Review Focus

- A row whose expectation silently matches by accident (e.g. comparing two empty trees) — every row asserts a value that only the intended source provides.
- Table order is not contractual: `Tree::Table` is a `BTreeMap`.
- Placeholders render during `get`, so a fixture containing `${..}` would test substitution, not merging — fixtures use literals only.
- The reload quirk tests must fail if the quirk is fixed (they assert the quirk, not its absence).
- Temp dirs are per test; no shared fixture state between nextest processes.

---

### Task 1: Harness

**Files:** create `tests/baseline/main.rs`, `tests/baseline/harness.rs`.

**Produces:**
- `enum Tree { Bool(bool), Int(i64), Str(String), List(Vec<Tree>), Table(BTreeMap<String, Tree>) }` + `fn tree(toml_like: &[(&str, Tree)])` helpers `int`, `str`, `table`.
- `enum Failure { Io, Parse, UnsupportedFormat }`.
- `struct Fixture` (temp config dir): `fn new() -> Self`, `fn file(&self, name: &str, text: &str) -> &Self`, `fn remove(&self, name: &str)`, `fn dir(&self) -> &Path`.
- `fn load_dir(fx: &Fixture, env_profiles: Option<&str>, explicit: &[&str]) -> Result<Tree, Failure>` (Toml), `fn load_dir_dynamic(..)` (Dynamic), `fn load_exact(fx, file, explicit) -> Result<Tree, Failure>`.
- `struct Reload` over a loaded dir with an `app` binding: `fn open(fx, explicit) -> Self`, `fn stage(&self) -> Result<Option<Tree>, Failure>` (`None` = no change), `fn commit(..)`.

- [ ] Write harness; one smoke test `harness_reads_a_single_base_file`. Run `cargo nextest run --test baseline` → passes.

### Task 2: Precedence and sources tables

**Files:** create `tests/baseline/precedence.rs`, `tests/baseline/sources.rs`.

- [ ] Precedence rows: base only; base < one profile; profiles in order (later wins); env profiles precede explicit (explicit wins a clash); duplicate profile merges twice (no observable change, pinned); deep table merge keeps sibling keys; array replaces whole; scalar replaces table and table replaces scalar; yaml over toml in `Dynamic` (yaml feature).
- [ ] Sources rows: directory load with no base → empty tree; missing profile skipped; malformed optional file → `Parse`; exact load with missing base → `Io`; unsupported extension → `UnsupportedFormat`; exact load missing profile skipped.
- [ ] Run `just test` → passes on both feature sets.

### Task 3: Reload equivalence and quirks

**Files:** create `tests/baseline/reload.rs`.

- [ ] Rows: unchanged sources stage nothing; an edited file stages the same tree a fresh load produces; edited profile keeps precedence over base after reload.
- [ ] Quirks: profile file created after load is ignored on reload; deleting a loaded file fails staging with `Io`.
- [ ] `just check` passes; open follow-up issues for both quirks; push; PR.
