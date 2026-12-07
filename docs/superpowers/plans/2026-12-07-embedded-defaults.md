# Embedded defaults (#88) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** an optional, application-owned base config file, parsed at compile time by
`aquifer::defaults!` (or at runtime by `Defaults::parse` for custom formats). It sits above
field defaults and below every plan and source, it's visible as the first source, and keys
that don't match the bound types are rejected.

**Architecture:** a new `crates/aquifer-value` crate takes the value tree, the template parser,
`Format` and the built-in parsers, so the proc macro parses with exactly the runtime code. The
macro emits a `StaticValue` tree, and `ConfigManagerBuilder::defaults` puts it in a base slot.
The source engine merges that slot first in every run. The typed read (`filled_root`) checks
the base's keys under each binding path against the type's declared schema.

**Tech Stack:** Rust 2024, MSRV 1.91; `syn`/`quote`/`proc-macro2` for the macro; `trybuild` for
compile-fail tests. No new third-party dependencies.

**Spec:** `docs/superpowers/specs/2026-12-07-embedded-defaults-design.md` (design PR #95).
Read it first; this plan doesn't repeat its reasoning.

## Global Constraints

- Three stacked PRs (`gh stack`), each building and passing `just check` alone, all targeting
  `release/stable-api`:
  1. `feat/value/88/crate`: Tasks 1–2;
  2. `feat/defaults/88/base`: Tasks 3–7;
  3. `feat/defaults/88/macro`: Tasks 8–10.
- PR size is ~500–1000 production lines, not counting docs, tests, `*.stderr` or the lockfile. PR 1
  is a move: its body counts moved lines apart from new ones.
- Titles: `type(scope)!: summary (#88)`. Never edit `CHANGELOG.md`, and never edit a version.
- **No new third-party dependencies.** The format crates move from `aquifer` into
  `aquifer-value`. `aquifer-macros` gains only `aquifer-value`, optionally.
- New crates go in `crates/<name>` and use the workspace's `version`, `rust-version`, `edition`,
  `license`, `authors`, `repository` and `lints`. `aquifer-value = { version = "=0.0.0", path =
  "crates/aquifer-value" }` goes in `[workspace.dependencies]`.
- `release-plz.toml`: add an `aquifer-value` package with `version_group = "aquifer"`,
  `git_tag_enable = false`, `git_release_enable = false`, like `aquifer-macros`.
- **Features only add API.** An app that never calls `.defaults(…)` loads, reads and reloads
  exactly as before, and `sources()` is unchanged.
- **Public paths don't change.** `aquifer::ConfigValue`, `aquifer::format::Toml`,
  `aquifer::SyntaxError` and the rest are re-exported from `aquifer-value`.
- Format features live on `aquifer-value` and are forwarded:
  `toml = [<aquifer's own deps, if any remain>, "aquifer-value/toml", "aquifer-macros?/toml"]`, and
  the same for `yaml`, `json`, `json5`, `ron` and `sonic-rs`.
- A new `embed` feature goes in every gate list: the justfile's `gate_features` and `features`
  loop, CI's `GATE_FEATURES` and features matrix, `.cargo/config.toml`'s `lint`, and
  `[package.metadata.docs.rs]`.
- Repo rules: tests go in `<module>/tests.rs`, never inline. Keep files under ~400 lines. Use one
  `use` per module path. Every type gets a `///` doc. No `//` comments in bodies. Run `just fmt`
  before each commit, and commit with `mise exec -- git`.
- Errors never quote config text. That's already true of `SyntaxError`, and it must stay true
  of `ParseError` and `UnknownDefault`.

## Review Focus

1. **Templated strings round-trip through `StaticValue`.** A base value `"${HOME}/x"`, a
   default `"${PORT:8080}"`, and a literal that needed escaping must resolve exactly as the
   same file read with `Memory::new(Toml, …)`. Test: Task 3's
   `to_value_matches_runtime_parse`.
2. **Base only, no sources.** `ConfigManager::builder().defaults(&D).load()` reads values from
   the base, `contains` is true, and `sources() == [Origin::Memory("defaults.toml")]`. Test:
   Task 5's `base_alone_loads`.
3. **On reload, a key a file stops setting falls back to the base value.** It must not keep
   the file's old value or go missing. Test: Task 5's `reload_restores_base_value`.
4. **Keys a binding accepts:** `rename`/`rename_all` names, serde aliases, `Option<Nested>`,
   a flattened struct's fields, any key into a flattened map. A typo is rejected with its path,
   key and type. Tests: Task 7's `check_*`.
5. **Numeric edge values in a compiled file.** `inf`/`nan` floats, and integers above `i64::MAX`
   from YAML and JSON. Each must emit valid tokens, and `to_value` must equal the runtime parse.
   Test: Task 9's `emits_numeric_edges`.

Also decided here (the plan's call, not the spec's): **a base whose top level isn't a table
is an error.** It's a compile error from the macro, and a `ConfigErrorKind::Parse` from
`Defaults::parse`. A non-table root can't sit under bound paths. Task 4 adds the
`Defaults::parse` test, and Task 9 the macro test.

---

## PR 1: `aquifer-value`, a pure move

### Task 1: Crate scaffold, value tree, templates and `ParseError`

**Files:**
- Create: `crates/aquifer-value/Cargo.toml`, `crates/aquifer-value/src/lib.rs`,
  `crates/aquifer-value/src/error.rs`, `crates/aquifer-value/src/error/tests.rs`
- Move (git mv, then fix paths): `src/value.rs` → `crates/aquifer-value/src/value.rs`,
  `src/value/ser.rs` → `crates/aquifer-value/src/value/ser.rs`, `src/parse.rs` →
  `crates/aquifer-value/src/parse.rs` (and any `tests.rs` beside them)
- Modify: `Cargo.toml` (workspace dep, aquifer dep), `release-plz.toml`, `src/lib.rs`,
  `src/error.rs`, and every `use crate::value::…` and `use crate::parse::…`
  (`src/codec/reader.rs`, `src/condition.rs`, `src/defaults.rs`, `src/defaults/variants.rs`,
  `src/resolve.rs`, `src/de/access.rs`, `src/reload/edit/section.rs`, `src/write/file_edit.rs`)

**Interfaces:**
- Produces, in `aquifer_value`:
  `pub enum ParseErrorKind { UnterminatedPlaceholder, Syntax(SyntaxError) /* added in Task 2 */, Message(String) }`
  (`#[non_exhaustive]`, `thiserror`, with the same messages `TemplateErrorKind` uses today);
  `pub struct ParseError` with `kind()` and `#[from] ParseErrorKind`; and
  `ConfigStr::parse(&str) -> Result<ConfigStr, ParseError>` and
  `ConfigValue::parsed_str(&str) -> Result<ConfigValue, ParseError>`.
- These were `pub(crate)` and become `#[doc(hidden)] pub` items, because aquifer still uses
  them: `ConfigValue::type_label`, `ConfigStr::rendered`, `ConfigStr::as_full`,
  `ConfigStr::as_literal`, `ConfigStr::kind` (the field), `StrKind`, `lookup_path`,
  `value::to_value`, `parse::render_template`.
- In aquifer: `impl From<ParseError> for TemplateError`, mapping each kind to the equal
  `TemplateErrorKind`, so every `?` keeps compiling and every message stays byte-identical.

- [ ] **Step 1:** Create the crate. Its dependencies are `serde` (workspace) and `thiserror`
  (workspace). Add it to `release-plz.toml` and to `aquifer`'s `[dependencies]`.
- [ ] **Step 2:** Write `error/tests.rs`: `unterminated_message_matches_template_error`
  asserts that `TemplateError::from(ConfigStr::parse("${a").unwrap_err()).to_string()` equals
  the message on `release/stable-api` today (copy the literal from the existing test in
  `src/tests` or `src/value` that pins it).
- [ ] **Step 3:** Move the files and make the helpers listed above `#[doc(hidden)] pub`. In
  `src/lib.rs`, re-export with `pub use aquifer_value::{ConfigStr, ConfigValue, Placeholder, Segment};`.
- [ ] **Step 4:** `cargo nextest run --workspace --features toml,yaml,json,json5,ron,sonic-rs,profiles,watch,tokio,dirs,serde,derive,write,zeroize`
  must pass with no test changed except its import paths. Then run `just doc` (intra-doc links
  to moved items now go through the re-exports).
- [ ] **Step 5:** `just fmt`, then commit: `refactor(value)!: move the value tree and templates into aquifer-value (#88)`.

### Task 2: `Format`, `FormatId`, `SyntaxError` and the built-in parsers

**Files:**
- Move: `src/format/id.rs`, `src/format/syntax.rs`, `src/format/tree.rs`,
  `src/format/toml/reason.rs` → `crates/aquifer-value/src/format/…`
- Split: each of `src/format/{toml,json,json5,yaml,ron,sonic}.rs`. The unit struct,
  `impl Format` and the parse/normalize functions move to
  `crates/aquifer-value/src/format/<name>.rs`. `impl Render`, `impl Edit` and the
  `edit` submodule stay in aquifer's file, now on `aquifer_value::format::<Name>`.
- Modify: `src/format/mod.rs` (re-exports; `Render` stays here), `Cargo.toml` (features
  forwarded; move each format crate's dependency to `aquifer-value` unless aquifer's
  `Render`/`Edit` still names it), `src/format/edit/jsonc.rs` and
  `src/format/toml/edit.rs` (`Location::of_offset` becomes `#[doc(hidden)] pub`), `src/error.rs`
  (`TemplateErrorKind::Syntax` is filled from `ParseErrorKind::Syntax`)

**Interfaces:**
- Produces: `aquifer_value::format::Format` with
  `fn parse(text: &str) -> Result<ConfigValue, ParseError>`. `ID` and `EXTENSIONS` are
  unchanged. Also `FormatId`, `SyntaxError`, `Location`, and the six format types behind the
  features `toml`, `yaml`, `json`, `json5`, `ron` and `sonic-rs` on `aquifer-value`.
- `SyntaxError::at` and `Location::of_offset` become `#[doc(hidden)] pub`.
- aquifer: `pub use aquifer_value::format::{Format, FormatId, Location, SyntaxError, …}` in
  `src/format/mod.rs`, so `aquifer::format::Toml` and `aquifer::Toml` still resolve. `Render`,
  `RenderSet`, `Edit` and `EditSet` stay in aquifer, with their impls on the now-foreign
  `Cons`, `Nil` and tuples.
- **Deviation (found while building):** `FormatSet`, `Cons`, `Nil`, `Enabled` and the tuple
  sets (`tuple_set!`) moved to `aquifer-value` as well (`src/format/set.rs`), re-exported at
  their old paths. Left in aquifer, `impl<F: Format> FormatSet for F` over the now-foreign
  `Format` conflicts with the tuple impls (E0119: the upstream crate may add `impl Format for
  (A,)`). `FormatSet::parse_by_extension`, `parse_first` and `parse_by_id` therefore return
  `ParseError`; aquifer's callers convert with `Into`.
- **Deviation, second E0119 (owner decision):** with `ConfigValue` foreign, aquifer's
  `impl Codec for ConfigValue` conflicts under `serde-blanket` with `impl<T: DeserializeOwned>
  Codec for T` (the upstream crate may add `Deserialize for ConfigValue`). Under
  `serde-blanket`, `ConfigValue` is therefore no `Codec`: `codec/impls/raw.rs` and its test are
  compiled out there, and the blanket's docs (crate docs, README, `Cargo.toml`) say so.

- [ ] **Step 1:** Move and split the files. Update `Format::parse`'s docs to name `ParseError`.
- [ ] **Step 2:** Forward the features. `aquifer-value` declares `toml = ["dep:toml"]` and the
  rest. `aquifer` declares `toml = ["aquifer-value/toml", …]`. (`aquifer-macros?/toml` is added
  in Task 9.)
- [ ] **Step 3:** Fix the custom-format examples in the docs (`src/format/edit/document.rs`
  and others) to return `Result<ConfigValue, ParseError>`, and re-export `ParseError` and
  `ParseErrorKind` from `aquifer` and `aquifer::format`.
- [ ] **Step 4:** `just check`. Every existing test must pass unchanged, apart from imports and
  custom `Format` impls in tests that return `ParseError`. `just package` must package all
  three crates.
- [ ] **Step 5:** Write `crates/aquifer-value/README.md` (a short paragraph: what the crate
  holds, and that most users want `aquifer`). `just fmt`, then commit:
  `refactor(format)!: Format and the built-in parsers in aquifer-value (#88)`.
- [ ] **Step 6:** This plan file rides in PR 1. Open it with a body that counts moved and
  new lines separately, and the migration line: "custom `Format::parse` returns
  `ParseError`".

---

## PR 2: the base slot and the binding check

### Task 3: `StaticValue`

**Files:**
- Create: `crates/aquifer-value/src/value/static_value.rs`,
  `crates/aquifer-value/src/value/static_value/tests.rs`
- Modify: `crates/aquifer-value/src/value.rs`, `crates/aquifer-value/src/lib.rs`, `src/lib.rs`
  (re-export `StaticValue`)

**Interfaces:**
- Produces: the spec's `pub enum StaticValue { Null, Bool(bool), Int(i128), Float(f64),
  Str(&'static str), Array(&'static [StaticValue]), Table(&'static [(&'static str, StaticValue)]) }`.
  `Str` holds `ConfigStr::to_source()` text. Also `pub fn to_value(&self) -> ConfigValue`.
  - `Str` is re-parsed with `ConfigStr::parse` and must not panic on bad input: an invalid
    hand-written `Str` becomes its literal text, recorded in the doc. The macro only emits
    valid text.
  - Every variant maps to the `ConfigValue` variant of the same name, and table order is kept.

- [ ] **Step 1:** Tests:
  - `to_value_matches_runtime_parse`: a hand-written `StaticValue` table with `"${HOME}/x"`,
    `"${PORT:8080}"`, a string whose source text needed escaping (take the escape form from
    `parse::render_template`), a nested table and an array. `to_value()` must equal
    `Toml::parse` of the same document.
  - `str_round_trips_to_source`: for each leaf, `ConfigStr::parse(src).to_source() == src`.
- [ ] **Step 2:** Run them and watch them fail. Implement. Run them again and watch them pass.
- [ ] **Step 3:** Commit: `feat(value): StaticValue, a static mirror of the value tree (#88)`.

### Task 4: `Defaults`

**Files:**
- Create: `src/managed/base.rs`, `src/managed/base/tests.rs`
- Modify: `src/managed/mod.rs`, `src/lib.rs` (`pub use managed::Defaults`)

**Interfaces:**
- Produces: `pub struct Defaults` (Clone, Debug that never prints values, Send + Sync), with:
  - `pub const fn from_static(label: &'static str, tree: &'static StaticValue) -> Defaults`,
    which is `#[doc(hidden)]` because the macro calls it;
  - `pub fn parse<F: Format>(label: impl Into<Cow<'static, str>>, text: &str) -> Result<Defaults, ConfigError>`;
    a parse failure is `ConfigErrorKind::Parse { origin: Origin::Memory(label), source }`;
  - `pub fn label(&self) -> &str`;
  - `impl From<&Defaults> for Defaults` (a clone).
- Internally: `pub(crate) fn tree(&self) -> Arc<ConfigValue>`. A static tree is converted
  once, by `OnceLock` or per manager (the builder decides, per the spec). A parsed tree is
  stored as an `Arc`.
- A top-level non-table is an error (see Review Focus): `ConfigErrorKind::Parse` with a
  `TemplateErrorKind::Message` that names neither the text nor its values.

- [ ] **Step 1:** Tests:
  - `parse_custom_format`: a test-only `Format` is parsed, and its label and tree come back;
  - `parse_reports_origin`: invalid TOML gives `Parse` with `Origin::Memory("defaults.toml")`;
  - `non_table_root_is_rejected`: a JSON `[1]` root is rejected;
  - `debug_hides_values`: `Debug` doesn't print a secret-looking value.
- [ ] **Step 2:** Watch them fail, implement, and watch them pass. Commit:
  `feat(defaults): Defaults, a base tree from a static or parsed file (#88)`.

### Task 5: The base slot, as the engine's first layer

**Files:**
- Modify: `src/managed/builder.rs` (a `defaults: Option<Defaults>` field and a
  `pub fn defaults(self, defaults: impl Into<Defaults>) -> Self`),
  `src/managed/source.rs` (`ConfigManager` keeps the base for reloads), `src/managed/discovery.rs`,
  `src/managed/source/load.rs` (reload and `reread_overriding` pass the base),
  `src/sources/engine.rs` (`run`/`run_overriding` take `base: Option<&BaseLayer>`; `Layers::new`
  starts `root` from it and pushes its origin first)
- Test: `src/managed/builder/tests.rs` or a new `src/managed/base/tests/slot.rs`

**Interfaces:**
- Consumes: `Defaults::tree()`, `Defaults::label()` (Task 4).
- Produces: `pub(crate) struct BaseLayer { origin: Origin, tree: Arc<ConfigValue> }` (or reuse
  `Defaults` directly, whichever the engine reads more simply). A second `.defaults(…)`
  call replaces the first. A base is never a write candidate.

- [ ] **Step 1:** Tests:
  - `base_alone_loads`: Review Focus 2.
  - `sources_override_base`: the base sets `a = 1` and `b = 1`, a `Memory` source sets
    `a = 2`, and `get("a") == 2`, `get("b") == 1`.
  - `base_beats_field_defaults`: a derived type with `#[config(default = "1")] x` reads `x`
    from the base when the base sets it, at two different binding paths with two different
    values. This is the motivating case from the spec.
  - `plans_see_base`: a test plan reads `round.merged()` in round 0 and sees a base key.
  - `reload_restores_base_value`: Review Focus 3 (a file in a tempdir, `Reloader::reload`).
  - `second_defaults_call_replaces`.
  - `base_is_not_written` (with `write`): `write_candidates()` never names the base.
  - `no_base_unchanged`: without `.defaults`, `sources()` and the root equal today's for the
    same plan.
- [ ] **Step 2:** Watch them fail, implement, and watch them pass. Then `just features` (the
  engine change must build with `write` off). Commit:
  `feat(defaults): a base slot under every plan and source (#88)`.

### Task 6: Serde aliases in `FieldSchema`

**Files:**
- Modify: `src/schema/mod.rs` (`FieldSchema` gains `pub aliases: &'static [&'static str]`),
  `crates/aquifer-macros/src/config/schema.rs` (collect every `#[serde(alias = "…")]` on the
  field, using `serde_attrs.rs` helpers; add one that collects repeated `alias` args), and
  every hand-written `FieldSchema` literal in tests and docs
- Test: `crates/aquifer-macros` or `tests/` derive tests beside the existing schema tests

- [ ] **Step 1:** Test `schema_records_aliases`: a field with `#[serde(alias = "a", alias = "b")]`
  has `aliases == ["a", "b"]`, and a field with none has `[]`.
- [ ] **Step 2:** Watch it fail, implement, and watch it pass. Commit:
  `feat(derive)!: record serde aliases in FieldSchema (#88)`.

### Task 7: The binding check and `UnknownDefault`

**Files:**
- Create: `src/managed/base/check.rs`, `src/managed/base/check/tests.rs`
- Modify: `src/managed/error.rs`
  (`UnknownDefault { path: String, key: String, type_name: &'static str }`),
  `src/managed/snapshot.rs` (`filled_root` and `config_with_snapshot` take
  `base: Option<&ConfigValue>` and check before filling field defaults), and its callers:
  `src/managed/source/read.rs`, `src/reload/reloader.rs`, `src/reload/binding.rs` (the
  `stage` trait method gets the base; bundling it with `resolvers` is the builder's call)

**Interfaces:**
- Produces: `pub(crate) fn check_base<T: Config>(base: &ConfigValue, path: &str) -> Result<(), ConfigError>`.
  - It looks up `base.get_path(path)`. Nothing there, or not a table, means `Ok`.
  - It compares keys against `T::SCHEMA.shape`:
    - `Struct(fields)`: a key must equal a field's `name` or one of its `aliases`. A table under
      a field whose `value()` is `ValueSchema::Config { schema, .. }` (seen through `Optional`)
      is checked recursively.
    - A `flatten` field whose value is `Config` adds its fields to the accepted set. Any other
      flattened value accepts every key.
    - `Undeclared`, `Value` and `Enum`, and a field value of `Map`, `Any`, `Struct` (traced)
      or `Enum`, are not judged.
  - `key` is dotted and relative to `path` (for example `tls.cert_fil`).
  - `type_name` is `std::any::type_name::<T>()`, or the nested type's `rust_type` when the key
    is inside one.
- The message, which the builder words: it names the path, the key and the type, and never a
  value.

- [ ] **Step 1:** Tests in `check/tests.rs`, one derived fixture type each:
  - `check_accepts_renamed_fields` (`rename_all = "kebab-case"`);
  - `check_accepts_aliases`;
  - `check_recurses_into_nested`, which also covers `Option<Nested>`;
  - `check_flattened_struct_and_map`;
  - `check_rejects_typo`: base `db.primary.prot` with `Db` at `db.primary` gives
    `UnknownDefault { path: "db.primary", key: "prot", type_name }` with `type_name` ending
    `Db`;
  - `check_ignores_user_sources`: the same typo in a `Memory` source and not in the base is
    accepted;
  - `check_allows_unbound_paths`.
- [ ] **Step 2:** Test `typo_fails_first_typed_read` through `get_config`, `bind` and
  `Reloader::bind`, each returning `UnknownDefault`.
- [ ] **Step 3:** Watch them fail, implement, and watch them pass. Then `just check`. Commit:
  `feat(defaults): reject base keys the bound type does not have (#88)`.
- [ ] **Step 4:** Open PR 2 and stack it on PR 1.

---

## PR 3: the `defaults!` macro

### Task 8: `ParseError` names the dotted key of a bad placeholder

**Files:**
- Modify: `crates/aquifer-value/src/error.rs` (`ParseError` gains `key: Option<String>` and
  `pub fn key(&self) -> Option<&str>`), the normalizers that call `ConfigStr::parse` while
  walking a tree (`format/toml.rs`'s `from_toml`, `format/yaml.rs`, `format/tree.rs`'s
  `Raw::into_value`), which track the key path, and `src/error.rs` (`From<ParseError>` maps a
  keyed error to `TemplateError::at(key, kind)`)

- [ ] **Step 1:** Test `placeholder_error_names_key`, once per compiled-in format: a document
  with `db.url = "${a"` gives `key() == Some("db.url")`. An array element's key is `items[2]`
  (use the path form `TemplateError::at` already uses for arrays elsewhere; check
  `src/codec` for it).
- [ ] **Step 2:** Watch it fail, implement, and watch it pass. Update the existing tests that
  pin the old unkeyed message, and say in the PR that the runtime message gains the key.
  Commit: `feat(value): a placeholder parse error names its key (#88)`.

### Task 9: `aquifer::defaults!` and the `embed` feature

**Files:**
- Create: `crates/aquifer-macros/src/defaults.rs` (argument parsing, format choice, expansion),
  `crates/aquifer-macros/src/defaults/emit.rs` (`ConfigValue` to `StaticValue` tokens),
  `crates/aquifer-macros/src/defaults/tests.rs`, `tests/ui_embed.rs`, `tests/ui_embed/*.rs`
  and `*.stderr`, and fixture files
- Modify: `crates/aquifer-macros/Cargo.toml`. It gets `aquifer-value` as an optional dependency,
  `embed = ["dep:aquifer-value"]`, and format features `toml = ["aquifer-value?/toml"]` and the
  rest. Also modify `crates/aquifer-macros/src/lib.rs` (a `#[proc_macro] pub fn defaults`
  behind `embed`), `Cargo.toml` (`embed = ["dep:aquifer-macros", "aquifer-macros/embed"]`, with
  every format feature adding `"aquifer-macros?/<fmt>"`), `src/lib.rs`
  (`#[cfg(feature = "embed")] pub use aquifer_macros::defaults;`), and the gate lists from
  Global Constraints.

**Interfaces:**
- Consumes: `Format::parse`, `ParseError::key`, `SyntaxError::location` (aquifer-value);
  `StaticValue` and `Defaults::from_static` (Tasks 3 and 4).
- Produces: `defaults!("path" [, format = Ident] [, crate = path])`, which expands to an
  expression of type `aquifer::Defaults` that is usable in a `static`. Its shape is
  `{ const _: &[u8] = include_bytes!("<absolute path>"); <root>::Defaults::from_static("<file name>", &<root>::StaticValue::Table(&[..])) }`.
  `crate = …` mirrors the derive's `#[config(crate = ..)]` through `Root`.
- Testable core: `fn expand(input: DefaultsArgs, manifest_dir: &Path) -> syn::Result<TokenStream>`.
  Unit tests call it with a tempdir and don't depend on trybuild's `CARGO_MANIFEST_DIR`.
- Format choice by extension, among the formats compiled into `aquifer-macros`: `toml`, then
  `yaml`/`yml`, then `json` (`SonicJson` ahead of `Json` when both are on, as in `Enabled`),
  then `json5` and `ron`. An unknown extension, or one whose feature is off, is an error that
  names the feature to enable. `format = X` accepts `Toml`, `Yaml`, `Json`, `Json5`, `Ron` and
  `SonicJson`.
- Errors are spanned on the path literal:
  - a missing file;
  - `"<file>:<line>:<col>: <syntax error>"`;
  - `"<file>: placeholder at '<key>': <kind>"`;
  - a non-table root.
  None of them quotes the text.

- [ ] **Step 1:** Unit tests in `defaults/tests.rs`:
  - `expands_table`;
  - `emits_numeric_edges` (Review Focus 5: `inf`, `-inf` and `nan` emit `f64::INFINITY`-style
    paths; YAML and JSON `18446744073709551615` emits as an `i128` literal);
  - `syntax_error_has_line_and_column`;
  - `placeholder_error_names_key`;
  - `unknown_extension_names_features`;
  - `format_override`;
  - `non_table_root_is_error`;
  - `missing_file`.
- [ ] **Step 2:** An end-to-end test (`tests/embed.rs`, `#![cfg(all(feature = "embed",
  feature = "toml"))]`): `static D: Defaults = aquifer::defaults!("tests/fixtures/defaults.toml");`.
  It loads through `.defaults(&D)`, and its values equal a `Memory` source of the same file.
- [ ] **Step 3:** trybuild cases in `tests/ui_embed/` for a syntax error, a placeholder error
  and an unknown extension. First confirm what `CARGO_MANIFEST_DIR` is under trybuild, and
  pick the fixture paths to match. If it isn't stable, keep only the cases whose message
  doesn't depend on it, and leave the rest to the unit tests.
- [ ] **Step 4:** Watch them fail, implement, and watch them pass. Then `just check` (the
  `features` loop now includes `embed`, which must build alone without any format: the
  macro then rejects every extension). Commit:
  `feat(embed): aquifer::defaults!, a base config file parsed at compile time (#88)`.

### Task 10: Docs

**Files:**
- Modify: `src/lib.rs` (a "Base defaults" section, with a doctest under
  `cfg_attr(all(feature = "embed", feature = "toml"), doc = …)` and a fixture file it can
  include), `README.md` (the feature table gains `embed`, and the order field defaults < base
  < sources), and the `Defaults` and `ConfigManagerBuilder::defaults` docs.
- The docs must state that **the file is compiled into the binary in plain text, so it must
  not hold secrets.** Use `${…}` placeholders for those.

- [ ] **Step 1:** Write the docs. Run `just test-doc` and `just doc`.
- [ ] **Step 2:** Commit: `docs(defaults): base defaults in the crate docs and README (#88)`.
  Open PR 3 and stack it on PR 2.
