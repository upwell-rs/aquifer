# Validation through vetter Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Opt-in validation of config types through vetter 0.1. It runs on every typed read and on
reload staging, and reports every violation at its full config path.

**Architecture:** `Config` gains a defaulted `validate(&self) -> Result<(), Invalid>` hook. The
typed-read path (`config_with_snapshot`) calls it right after decoding and turns a failure into
`ConfigErrorKind::Invalid`. Under the `validate` feature, `#[config(validate)]` makes
`#[derive(Config)]` expand vetter's rules through `vetter_macros_core::expand_validate` and override
the hook.

**Tech Stack:** Rust 2024, MSRV 1.91; vetter 0.1 and vetter-macros-core 0.1; syn/quote.

**Spec:** `docs/superpowers/specs/2026-12-07-validation-design.md`

## Global Constraints

- **Opt-in.** Validation is opt-in per type with `#[config(validate)]`, and the whole integration is
  behind the off-by-default `validate` feature. A type without the attribute is never checked.
- **Features only add API.** `Config::validate`, `Invalid` and `Violation` exist with or without the
  feature, and the feature adds only the vetter bridge and the derive support.
- **Dependencies:**
  - aquifer gets `vetter = { version = "0.1", default-features = false, optional = true }`;
  - aquifer-macros gets `vetter-macros-core = { version = "0.1", optional = true }`;
  - no other new dependencies.
- **Paths.** vetter's own types never appear in aquifer's public API; they are reachable only under
  `#[doc(hidden)] __private`.
- **No values in errors.** An error never quotes a config value.
- **Ordering:**
  - violations keep vetter's order;
  - the paths in `ConfigErrorKind::Invalid` are full: the binding path joined with vetter's path.
- **Generated code** names vetter as `<root>::__private::vetter`, through the derive's `Root`, so
  `crate = ..` keeps working.
- **Base:** the implementation branch `feat/validate/93/vetter` starts from `release/stable-api`
  after stack #97 (#88) has merged, and stacks on this design PR (#100).
- **House rules:**
  - tests live in `<module>/tests.rs` or `tests/<topic>.rs`, never inline;
  - files stay around 400 lines;
  - one `use` per module path;
  - `///` on every type, and no `//` in function bodies;
  - no CHANGELOG or version edits.
- **PR rules.** The PR stays around 500–1000 production lines (tests and docs excluded) and goes in
  a GitHub stack with #100.

## Review Focus

1. **A `validate` that returns `Err` with no violations is still a failure.** The error's message
   says no violation was recorded, and a reload with it is rejected.
2. **Violations on the whole type** (a `schema` check, whose vetter path is empty) report the
   binding path itself. A binding at the root path `""` reports vetter's path unprefixed. An index
   segment joins without a dot: `items` + `[3].name` is `items[3].name`.
3. **A reload whose new values fail validation** is rejected, and the previous value stays live,
   both in `Live<T>` and in `get_config`.
4. **`#[config(validate)]` on an enum** is a spanned compile error from vetter ("supports structs
   only"), not a panic or an unspanned error.
5. **A `#[validate(nested)]` field whose type is a `Config` without `#[config(validate)]`** fails to
   compile, with an error naming the missing `Validate` impl. The docs say to put
   `#[config(validate)]` on the nested type too.

---

### Task 1: The `Config::validate` hook and `ConfigErrorKind::Invalid`

**Files:**
- Create: `src/managed/invalid.rs`, with `Invalid` and `Violation`
- Create: `src/managed/invalid/tests.rs`
- Modify:
  - `src/managed/mod.rs`, for the `Config::validate` default method and to declare and re-export
    `invalid`;
  - `src/lib.rs`, to re-export `Invalid` and `Violation` at the root;
  - `src/managed/error.rs`, for the new variant;
  - `src/managed/snapshot.rs` (`config_with_snapshot`), to call the hook.
- Test: `tests/validate_hook.rs`, end to end with a hand-written `impl Config` and no vetter

**Interfaces:**
- **Produces:**
  - **The hook.** `Config::validate(&self) -> Result<(), Invalid>` with the default `Ok(())`. Its
    doc says the derive's `#[config(validate)]` fills it, and that a hand-written impl may override
    it.
  - **`Invalid`** is `Clone`, `Debug`, `Default`, `PartialEq` and `Eq`, and has:
    - `new() -> Self`;
    - `push(&mut self, path: impl Into<String>, rule: &'static str, message: impl Into<String>)`;
    - `iter(&self) -> impl ExactSizeIterator<Item = &Violation>`;
    - `len(&self) -> usize` and `is_empty(&self) -> bool`;
    - `into_result(self) -> Result<(), Self>`, which is `Ok` when empty;
    - `pub(crate) fn under(self, path: &str) -> Self`, which prefixes every violation's path.
  - **`Violation`** is `Clone`, `Debug`, `PartialEq` and `Eq`, and has:
    - `path(&self) -> &str`;
    - `rule(&self) -> &'static str`;
    - `message(&self) -> &str`.
  - **The variant.** `ConfigErrorKind::Invalid { path: String, type_name: &'static str, invalid:
    Invalid }`.

- [ ] **Step 1: Write the failing tests.**

  `src/managed/invalid/tests.rs`:
  - `under_joins_paths`: with violations at `"port"`, `"[3].name"` and `""`, `under("server")`
    gives `server.port`, `server[3].name` and `server`, and `under("")` leaves them unchanged.
  - `into_result_is_ok_only_when_empty`.

  `tests/validate_hook.rs`, using a hand-written `struct Pool { min: u32, max: u32 }`. Its `Codec`
  is written by hand, as in the `Config` doc example, and its `validate` pushes `("min", "order",
  "min must not exceed max")` when `min > max`, plus `("max", "range", "at most 64")` when
  `max > 64`:
  - `valid_config_reads`: `pool.min = 1`, `pool.max = 4` reads.
  - `every_violation_reported_with_binding_path`: `min = 9`, `max = 99` makes `get_config::<Pool>`
    fail with `ConfigErrorKind::Invalid`. Its violations' paths are exactly `["pool.min",
    "pool.max"]`, in that order. `type_name` is `Pool::NAME`, and the error's `Display` contains
    both paths and neither `9` nor `99`.
  - `empty_invalid_is_a_failure`: a type whose `validate` returns `Err(Invalid::new())` fails, with
    a `Display` that says no violation was recorded.
  - `failed_reload_keeps_previous`: bind `Pool` through `Reloader` on a temp file with
    `min = 1, max = 4`, rewrite it to `min = 9`, and reload. The reload returns an error, and both
    the `Live<Pool>` and `get_config` still read `max == 4`.
  - `default_hook_never_fails`: a type that doesn't override `validate` reads as before.

- [ ] **Step 2: Run the tests and see them fail to compile.**

  Run: `cargo nextest run -p aquifer --all-features -E 'test(/under_joins|into_result|violation|empty_invalid|failed_reload|default_hook|valid_config/)'`

  Expected: compile errors, because `Invalid` and `Config::validate` don't exist yet.

- [ ] **Step 3: Implement `Invalid` and `Violation`, the default method, the variant, and the
  call.**
  - **The call.** In `config_with_snapshot`, right after a successful decode and before building
    the snapshot:

    ```rust
    value.validate().map_err(|invalid| ConfigErrorKind::Invalid {
        path: path.to_string(),
        type_name: T::NAME,
        invalid: invalid.under(path),
    })?;
    ```

  - **Display.** `ConfigErrorKind::Invalid` reads `invalid config at '<path>' (<type_name>): <n>
    violation(s)`, then one `\n  <path>: <rule>: <message>` line per violation. When `invalid` is
    empty, it reads `invalid config at '<path>' (<type_name>): validation failed without recording
    a violation`.
  - **Joining paths in `under`.** An empty prefix leaves the path as it is. An empty path becomes
    the prefix. A path starting with `[` is appended without a dot. Anything else joins with `.`.

- [ ] **Step 4: Run the tests and see them pass.**

  Run: the same command as step 2. Expected: everything passes.

- [ ] **Step 5: Run `just check`.** Expected: exit 0. With no derive change yet, every other test
  is unchanged.

### Task 2: The `validate` feature and `#[config(validate)]`

**Files:**
- Modify:
  - `Cargo.toml`: the `vetter` workspace dependency and the optional dependency; the feature
    `validate = ["derive", "dep:vetter", "aquifer-macros/validate"]`; `validate` added to
    `[package.metadata.docs.rs]`;
  - `crates/aquifer-macros/Cargo.toml`: the `vetter-macros-core` dependency and the feature
    `validate = ["dep:vetter-macros-core"]`;
  - `crates/aquifer-macros/src/lib.rs`: `#[proc_macro_derive(Config, attributes(config,
    validate))]`, plus the `#[config(validate)]` docs;
  - `crates/aquifer-macros/src/config/attrs.rs`: `ContainerArgs` gets a `validate: Option<Path>`
    flag (the span of the `validate` word);
  - `crates/aquifer-macros/src/config/mod.rs`: the hook override in the `impl Config`, and vetter's
    expansion after it;
  - `src/lib.rs`: under `cfg(feature = "validate")`, `__private` gets `pub use vetter;` and
    `pub fn invalid_from_vetter<E: vetter::ErrorSet>(errors: vetter::ValidationErrors<E>) ->
    Invalid`, plus a crate-docs section "Validation", with a doctest gated on the feature;
  - `README.md`: the feature table row, and a "Validation" section;
  - the gate lists, as in #88's `embed`: justfile `gate_features` and the `features` loop,
    `.github/workflows/ci.yaml` `GATE_FEATURES` and the matrix, the `.cargo/config.toml` `lint`
    alias.
- Create:
  - `crates/aquifer-macros/src/config/validate.rs`, holding
    `expand_validate(item: &DeriveInput, root: &Root, flag: &Path) -> syn::Result<(TokenStream,
    TokenStream)>`;
  - `crates/aquifer-macros/src/config/validate/tests.rs`.
- Test:
  - `tests/validate.rs`, `#![cfg(feature = "validate")]`;
  - `tests/ui_validate.rs` and `tests/ui_validate/*.{rs,stderr}`.

**Interfaces:**
- **Consumes:**
  - Task 1's `Config::validate` and `Invalid::push`.
  - `vetter_macros_core::expand_validate(&DeriveInput) -> syn::Result<TokenStream>`. It reads
    `#[validate(crate = path)]` from the input's attributes.
- **Produces, in `expand_validate`:**
  - **The input clone.** It clones `item` and appends `#[validate(crate = <root>::__private::vetter,
    no_async)]` to its attributes. `no_async` because aquifer reads synchronously.
  - **Vetter's expansion.** It runs `vetter_macros_core::expand_validate` on the clone.
  - **What it returns:**
    - the hook's tokens, `fn validate(&self) -> Result<(), <root>::Invalid> { match
      <root>::__private::vetter::ValidateExt::validate_all(self) { Ok(()) => Ok(()), Err(errors) =>
      Err(<root>::__private::invalid_from_vetter(errors)) } }`;
    - vetter's expansion.
  - **Without the feature** (`!cfg!(feature = "validate")`), it returns `syn::Error::new_spanned(flag,
    "`#[config(validate)]` needs aquifer's `validate` feature")`.
- **Produces, in `invalid_from_vetter`:** one `Violation` per vetter error, in order:
  - the path is `error.path().to_string()`;
  - the rule is `error.rule()`;
  - the message is `error.kind().to_string()`, plus ` (<constraint>)` when `error.constraint()` is
    `Some` and not `Constraint::Opaque`. That is vetter's `Display` without the path prefix.

- [ ] **Step 1: Write the failing tests.**

  `crates/aquifer-macros/src/config/validate/tests.rs`:
  - `#[cfg(feature = "validate")] expands_hook_and_rules`: the expansion of a struct with
    `#[config(validate)]` and `#[validate(range(min = 1, max = 65535))] port: u16` contains
    `fn validate`, `::aquifer::__private::vetter` and `no_async`.
  - `#[cfg(feature = "validate")] crate_path_is_used`: with `#[config(crate = ::facade::aquifer,
    validate)]`, every vetter path is under `::facade::aquifer::__private::vetter`.
  - `#[cfg(feature = "validate")] enum_is_spanned_error`: the error contains "structs only".
  - `#[cfg(not(feature = "validate"))] needs_feature`: the error message contains "`validate`
    feature".
  - `without_flag_no_validate`: a struct without the flag expands with no `fn validate` and no
    `vetter`.

  `tests/validate.rs`, on the derived `#[config(validate)] struct Server { #[validate(length(min =
  1, max = 253))] host: String, #[validate(range(min = 1, max = 65535))] port: u16, #[validate(nested)]
  pool: Pool }` with `#[config(validate)] struct Pool { #[validate(range(max = 64))] max: u32 }`,
  bound at `server`:
  - `valid_reads`.
  - `all_violations_with_paths`: `host = ""`, `port = 0` and `pool.max = 99` give the paths
    `["server.host", "server.port", "server.pool.max"]`, with the rules `length`, `range` and
    `range`. No message contains `99`.
  - `optional_nested`: `Option<Pool>` set to an invalid value reports `server.pool.max`; left
    unset, it reads.
  - `schema_check`: a `#[validate(schema = check_order)]` type whose function fails reports the
    binding path itself, `server`.
  - `unflagged_type_not_checked`: the same fields without `#[config(validate)]` read
    `port = 0` without error.
  - `reload_rejected_keeps_previous`: the derived version of Task 1's reload test.

  `tests/ui_validate/`, compiled with the gate features, which include `validate`:
  - `enum_rejected.rs`;
  - `nested_needs_validate.rs`, a `#[validate(nested)]` field whose `Config` type has no
    `#[config(validate)]`.

- [ ] **Step 2: Run the tests and see them fail.**

  Run: `cargo nextest run -p aquifer -p aquifer-macros --all-features -E 'test(/validate|violations|nested|schema_check|unflagged|reload_rejected|valid_reads/)'`

  Expected: compile errors, because the `validate` feature doesn't exist yet.

- [ ] **Step 3: Implement the plumbing.**

  The dependencies, the features, the hook and expansion described above, `invalid_from_vetter`,
  and `validate` in every gate list.

- [ ] **Step 4: Run the tests and see them pass.**

  Run: the same command as step 2. Expected: everything passes. Then run `TRYBUILD=overwrite`
  once for the new UI cases, and read every `.stderr` it writes to check it.

- [ ] **Step 5: Write the docs.**
  - **The crate docs' "Validation" section:**
    - the derive example, as a doctest under `cfg(feature = "validate")`;
    - opting in with `#[config(validate)]`;
    - that nested types need `#[config(validate)]` too;
    - not deriving vetter's `Validate` as well;
    - the hand-written hook;
    - that with vetter's `ValidateExt` also in scope, `value.validate()` is ambiguous between the
      two traits, so call `Config::validate(&value)`.
  - **The README:** the `validate` row in the feature table, and a short "Validation" section.

- [ ] **Step 6: Run `just check`.** Expected: exit 0. That includes `validate` alone, which must
  build and lint clean, and `cargo deny check`.

## Deviations

(Recorded during execution.)
