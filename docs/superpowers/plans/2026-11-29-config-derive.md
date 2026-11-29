# `#[derive(Config)]` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `aquifer::Config`, a derive that emits a config type's full static schema as consts,
plus `ConfigPath` and its path-free `*_declared` APIs.

**Architecture:** `ConfigPath` and the `_declared` APIs land in aquifer first (usable by hand);
then a proc-macro crate ports upwell's `#[config]` expansion as a derive, re-exported behind
the default-on `derive` feature; compile-fail cases close it out.

**Tech Stack:** Rust 2024, syn 2 (`full`), quote, proc-macro2, trybuild.

**Spec:** `docs/superpowers/specs/2026-11-29-config-derive-design.md`

## Global Constraints

- MSRV 1.91; `just check` green with all and default features; features only add API.
- Dependencies limited to `syn`, `quote`, `proc-macro2` (macro crate) and `trybuild` (dev).
- `#[config(...)]` is the only helper attribute; unknown keys are compile errors.
- No `upwell` names, linkme or wasm gating in the expansion.

## Review Focus

- A serde-renamed field (`rename`, `rename_all`, `rename_all_fields`) reports the serde name in
  `SCHEMA` and keys its `DEFAULTS` entry the same way.
- `#[config(default = "..")]` on a type that also derives `Default` compiles.
- A path-less type cannot reach `get_declared` (compile error), a pathed one can.
- `#[serde(skip)]` fields and variants are absent from `SCHEMA`; `Option` fields are not required.
- Expansion paths resolve through `crate = path` when aquifer is re-exported.

---

### Task 1: `ConfigPath` and the `_declared` APIs

**Files:** Create `src/managed/declared.rs`, `src/managed/declared/tests.rs`; modify
`src/managed/mod.rs`, `src/lib.rs`.

**Interfaces — Produces:** `pub trait ConfigPath: ConfigProperties { const PATH: &'static str; }`
(exported at the root); `ConfigBinding::declared::<T: ConfigPath>() -> ConfigBinding`;
`ConfigManager::<F>::get_declared::<T: ConfigPath>(&self) -> Result<T, ConfigError>`;
`ConfigManager::<F>::with_declared::<T: ConfigPath>(self) -> Self`;
`Reloader::bind_declared::<T: ConfigPath>(&self) -> Result<Live<T>, ConfigError>`.

- [ ] Tests with a hand-written `ConfigPath` type: each `_declared` call equals its path-taking
  twin at `T::PATH` (value read, binding path, live value).
- [ ] Implement as one-line delegations; `cargo nextest run --all-features managed::declared` → PASS.
- [ ] Commit `feat(config): add ConfigPath and path-free declared APIs`.

### Task 2: the derive

**Files:** Create `crates/aquifer-macros/{Cargo.toml, src/lib.rs, src/case.rs, src/location.rs,
src/root.rs, src/config/{mod.rs, attrs.rs, defaults.rs, schema.rs, serde_attrs.rs}}` and their
`tests.rs`; `tests/derive.rs`. Modify `Cargo.toml` (members `crates/*`, `derive` feature),
`src/lib.rs`.

**Interfaces — Consumes:** `ConfigPath` (Task 1). **Produces:** `aquifer::Config`.

- [ ] Port unit tests (`type_text`, `doc_text`, case rules) and add `attrs` parsing tests
  (container/field/variant keys, unknown key errors).
- [ ] Integration tests in `tests/derive.rs`: struct schema (serde names under `rename_all`,
  docs, `declared_type`, `default`, `required`, `flatten`, skipped field absent); enum schema
  (tagging, renamed variants, `#[config(default)]` variant); `DEFAULTS` applied by
  `get_config` with a `${..}` template; `NAME` override; `ConfigPath::PATH` only with `path`;
  `get_declared` reads it; a type deriving both `Default` and `Config` with a field default.
- [ ] Port the expansion; `cargo nextest run --workspace --all-features` → PASS.
- [ ] Commit `feat(derive): add #[derive(Config)] with static schema consts`.

### Task 3: compile-fail cases and docs

**Files:** Create `tests/ui.rs`, `tests/ui/*.rs` + `.stderr`; modify `CHANGELOG.md`,
`README.md`, `src/lib.rs` docs.

- [ ] UI cases: unknown container key, unknown field key, union, generic type, two default
  variants, default on a tuple field, non-string default, `get_declared` on a path-less type.
- [ ] `TRYBUILD=overwrite` once, review every `.stderr`, then `cargo nextest run --all-features ui` → PASS.
- [ ] Commit `test(derive): pin derive diagnostics with trybuild`.
