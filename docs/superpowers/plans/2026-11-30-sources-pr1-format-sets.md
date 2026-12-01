# Static format sets (sources PR 1 of 8) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Reworked after the owner's review of #38 (2026-11-30).** The tasks below were executed as
> written, then superseded: `AnyFormat`, `Formats`, `Dynamic`, `into_dynamic` and the indexed
> `FormatSet::format` are gone. `FormatSet` now dispatches statically
> (`claims`, `parse_by_extension`, `parse_first`, `claim`/`extensions`), a blanket impl makes
> every `Format` a set of one, and `ConfigManager<S = Enabled>`, `Reloader<S = Enabled>` and
> `StagedReload<S = Enabled>` keep the set. Reload bindings stage with the `ResolverChain`.
> Duplicates are dropped per extension, not per id. See the spec's approach 3 note.
> Task 3's powerset was later trimmed: the format features run only with none and with all
> (the owner's decision), and `just features` adds each non-format feature alone.

**Goal:** Formats become stateless types with an open `FormatId`, composed as static sets
(`Cons<MyFormat, Enabled>`) and converted once into a runtime `Formats` list.

**Architecture:** `crate::format` owns the whole model: `FormatId`, `Format`, `AnyFormat`
(`fn`-pointer erasure), `FormatSet` over `Nil`/`Cons`/tuples, `Enabled` built by `impl_set!`,
and `Formats`. `Toml` and `Yaml` live in the feature-gated `format::toml` and `format::yaml`.
`ConfigManager<F>` keeps its parameter for now, bound by `FormatSet`, and stores the converted
`Formats` so a reload re-reads with the load's set.

**Tech Stack:** Rust 2024, MSRV 1.91; `toml`, `serde_yaml_ng` (existing, optional).

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md` (sections Formats (#2),
The manager boundary, Features, Migration, The baseline, Implementation PRs item 1).

## Global Constraints

- No new dependency. Features only add API. Every combination of `toml` and `yaml` builds, and
  `Cons<MyFormat, Enabled>` compiles under each.
- `FormatId(&'static str)` with `new`, `as_str`, `Display`; derives `Clone, Copy, Debug,
  PartialEq, Eq, Hash, PartialOrd, Ord`.
- `Toml`: ID `"toml"`, EXTENSIONS `["toml"]`. `Yaml`: ID `"yaml"`, EXTENSIONS `["yaml", "yml"]`.
- `Enabled` order is toml, then yaml (today's `Dynamic` order).
- An earlier set entry wins an extension or id a later one also claims; duplicates are dropped at
  conversion, never rejected by the type system.
- Removed: the `FormatId` enum, `ConfigManager::format()`, the old `Format::{ID, parsers}`,
  `format::toml::{from_str, from_toml}` and `format::yaml::{from_str, from_yaml}` as public API.
- Kept until PR 4: `ConfigManager<F>` (bound `F: FormatSet`), `Dynamic` (now `type Dynamic =
  Enabled`), `into_dynamic`, and concrete `FormatSet` impls for `Toml` and `Yaml`.
- No error message contains a resolved config value. The baseline passes unedited.
- Tests in `<module>/tests.rs`; files near 400 lines split.

## Review Focus

- A user's `Cons<MyFormat, Enabled>` with no format feature (`Enabled = Nil`) loads its own
  files. Pinned by `tests/format_set.rs` under every `just features` entry.
- `Cons<Toml, Enabled>` with `toml` on reads `application.toml` once, not twice. Test in Task 2.
- A reload of a manager loaded with a custom set re-reads with that set, after `Reloader::new`
  erased the type. Test in Task 2.
- `ConfigManager::<Nil>::from_str` is `UnsupportedFormat`, never a panic. Test in Task 2.
- Extensions match exactly: `for_extension("TOML")` is `None`. Test in Task 1.

---

### Task 1: The format-set model

**Files:** Create `src/format/{id.rs,any.rs,set.rs,formats.rs}`, `src/format/set/tests.rs`,
`src/format/formats/tests.rs`; modify `src/format/mod.rs`.

**Interfaces — Produces** (all `pub`, under `aquifer::format`):
- `FormatId::{new(&'static str) -> Self, as_str(self) -> &'static str}` (both `const`).
- `trait Format: 'static { const ID: FormatId; const EXTENSIONS: &'static [&'static str];
  fn parse(text: &str) -> Result<ConfigValue, TemplateError>; }`
- `AnyFormat` (`Clone, Copy`, manual `Debug` showing id and extensions): `of::<F>()`, `id`,
  `extensions`, `parse`.
- `trait FormatSet: 'static { const LEN: usize; fn format(index: usize) -> AnyFormat; }`;
  `format` panics when `index >= LEN` (documented under `# Panics`).
- `Nil`, `Cons<H, Tl>(PhantomData<fn() -> (H, Tl)>)`, tuple impls `(A,)`..`(A, B, C, D, E, F)`
  through a private `tuple_set!` macro.
- `Formats` (`Clone, Debug`): `of::<S>()`, `enabled()`, `for_extension(&str) ->
  Option<AnyFormat>`, `extensions() -> impl Iterator<Item = (&'static str, AnyFormat)> + '_`.
  Stored as one `Arc<[(&'static str, AnyFormat)]>` extension table built by `of`: walk the set
  in order, skip a format whose id was already seen, skip an extension already claimed.

- [ ] Write the tests with test formats `Alpha` (`"alpha"`, `["a", "shared"]`), `Beta`
  (`"beta"`, `["b", "shared"]`) and `AlphaAgain` (`"alpha"`, `["again"]`):
  - `FormatId::new("toml")`: `as_str() == "toml"`, `to_string() == "toml"`.
  - `AnyFormat::of::<Alpha>()` reports Alpha's id and extensions and parses with `Alpha::parse`.
  - `Nil::LEN == 0`; `Cons<Alpha, Cons<Beta, Nil>>` and `(Alpha, Beta)` both have `LEN == 2`
    and ids `[alpha, beta]` in order; `(Alpha,)::format(1)` and `Nil::format(0)` panic.
  - `Formats::of::<(Alpha, Beta)>().extensions()` is `[(a, alpha), (shared, alpha), (b, beta)]`.
  - `Formats::of::<(Beta, Alpha)>().for_extension("shared")` is beta (the head wins).
  - `Formats::of::<(Alpha, AlphaAgain)>()`: `for_extension("again")` is `None` (duplicate id
    dropped).
  - `for_extension("A")` and `for_extension("")` are `None`.
- [ ] Add the types with `todo!()` bodies; run `cargo nextest run -p aquifer format::` and see
  the tests fail (panics at `todo!`).
- [ ] Implement; the same command passes.
- [ ] `just fmt && just check`; commit `feat(format): FormatId, Format, AnyFormat, FormatSet and Formats`.

### Task 2: Built-in formats, `Enabled` and the manager

**Files:** Modify `src/format/{mod.rs,toml.rs,yaml.rs,set.rs,tests.rs}`,
`src/managed/{source.rs,discovery.rs,mod.rs}`, `src/managed/source/tests.rs`, `src/lib.rs`;
create `tests/format_set.rs`.

**Interfaces — Consumes:** Task 1. **Produces:** `format::toml::Toml`, `format::yaml::Yaml`
(unit structs, `Clone, Copy, Debug, Default`), `Enabled`, root re-exports of `Format,
FormatId, AnyFormat, FormatSet, Cons, Nil, Enabled, Formats, Toml, Yaml, Dynamic`.

- [ ] Tests:
  - `format/tests.rs`: the syntax-error tests call `Toml::parse` / `Yaml::parse`; new test
    `enabled_lists_the_enabled_formats_toml_first`: the ids of `Formats::enabled()`'s
    extensions, deduplicated, equal `["toml" if toml, "yaml" if yaml]` (built with `cfg!`).
  - `managed/source/tests.rs`: `ConfigManager::<Nil>::from_str("port = 1")` is
    `UnsupportedFormat { path: "<in-memory>" }` (replaces the `NoFormat` test).
  - `tests/format_set.rs`, a `TestFormat` (`"test"`, `["test"]`, parses `key = value` lines into
    a table of `parsed_str` leaves) and `type Mine = Cons<TestFormat, Enabled>`:
    - `ConfigManager::<Mine>::load_in_explicit` reads `application.test`.
    - `ConfigManager::<Mine>::from_str` parses with `TestFormat` (the head).
    - a reload through `Reloader::new` re-reads `application.test` after an edit.
    - `Cons<Shadow, Enabled>` (`"shadow"`, `["toml"]`) parses `application.toml` with `Shadow`.
    - `#[cfg(feature = "toml")]`: `Cons<Toml, Enabled>` lists `application.toml` once in
      `sources()`.
- [ ] Run `cargo nextest run --workspace --all-features` and see them fail to compile.
- [ ] Implement:
  - `Toml`/`Yaml` implement `Format` (the old `from_str` bodies become `parse`; `from_toml` and
    `from_yaml` become private) and, temporarily, `FormatSet` (`LEN = 1`).
  - `set.rs`: crate-private `impl_set!` and `Enabled = Set2` exactly as the spec's
    `format/set.rs` block.
  - `ConfigManager<F = Dynamic>`: `impl<F: FormatSet>`; the `format: FormatId` field becomes
    `formats: Formats`, set from `Formats::of::<F>()` at load and reused by `reread`;
    `from_str` parses with `F::format(0)` or fails `UnsupportedFormat` when `F::LEN == 0`.
    `format()`, `FormatId` (enum), the old trait and `parsers_for` go. `Dynamic` becomes
    `pub type Dynamic = Enabled`.
  - `Discovery::read` takes `&Formats`: a directory stem tries `formats.extensions()` in order;
    an exact file uses `formats.for_extension(ext)`.
- [ ] `cargo nextest run --workspace --all-features` and with `--no-default-features` pass,
  baseline included.
- [ ] CHANGELOG (Added, Changed, Removed; breaking); `just fmt && just check`; commit
  `feat(format)!: static format sets and an open FormatId`.

### Task 3: The feature powerset and AGENTS.md

**Files:** Modify `justfile`, `.github/workflows/ci.yaml`, `AGENTS.md`.

- [ ] `just features`: the powerset of `toml` and `yaml` (`""`, `toml`, `yaml`, `toml,yaml`)
  generated from one list, then `watch`, `tokio`, `dirs`, `derive` alone. The CI matrix gains
  `"toml,yaml"`. `profiles` joins the list in PR 7, when the feature exists.
- [ ] `AGENTS.md`: formats and profiles are features of `aquifer`, not companion crates (drop the
  `aquifer-toml`, `aquifer-yaml`, `aquifer-profiles` examples); the `just features` description
  names the powerset.
- [ ] `just features` passes all 8 entries; `just check`; commit
  `ci(features): build the powerset of the format features`.
