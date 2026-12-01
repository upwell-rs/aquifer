# Public sources, plans and the manager builder (sources PR 5 of 8) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Applications compose their own configuration loading. `aquifer::sources` publishes:

- the sources: `Source`, `File`, `Memory`, `Origin` and `Presence`;
- the plans and the engine API they use: `Plan`, `Round`, `Read`, `Probe`, `Requests`, `Phase`
  and `Flow`;
- the composition plans: `Nothing`, `Chain`, `Single`, `Sources`, `Plans` and `BoxedPlan`;
- the loading primitives: `Files`, `FilePattern`, `PatternError` and `InvalidName`.

`ConfigManager::builder()` and `ConfigManager::load(plan)` run any of these.

**Architecture:** This PR has two halves, matching the seam the coordinator named.

- **Half A: public types and engine features.**
  - `ConfigError` gains `MissingSource`, `Source`, `RoundLimit` and `UnknownProbe`, and `Parse`
    carries an `Origin`. The engine returns `ConfigError` directly, so `RunError` and
    `legacy_error` go.
  - `Round` gains `merged`, `previous` and `get`, plus the `Read` type. `Requests` gains
    `layer_without`.
  - Deferred items picked up: `Origin::Custom`, `File::new`, `Memory::{labelled, tree}`,
    `Files::{formats, format}`, and `Source` for `Arc<S>`.
  - `sources` becomes a public module.
- **Half B: composition and the builder.**
  - `Chain`, `Sources`, `BoxedPlan` and `Plans`.
  - `ConfigManagerBuilder<P, S = Enabled>`, `ConfigManager::{builder, load}`, and
    `builder().directories(&dirs)` under `dirs`.
  - The manager stores a `BoxedPlan`, so `managed::discovery::Discovery` goes. The legacy
    loaders become `#[doc(hidden)]` wrappers over the builder.
  - `load_in_with_formats` goes. Its callers move to `builder().formats::<S>()`.
  - Precedence docs, the README example, the CHANGELOG, and the design doc's Implementation PRs
    section.

After half A the production diff is measured. If the projection passes about 1000 lines, stop
and propose splitting at this seam.

**Tech Stack:** Rust 2024, MSRV 1.91; no new dependency.

> **Reworked onto the static format set (owner review of the stack, 2026-12-01).** The two
> halves are now two PRs: this one (#44) is half A, and half B (composition and the builder)
> is the next PR in the stack. Formats are types throughout, so read the task text below with
> these substitutions:
>
> - `Plan<S: FormatSet = Enabled>` with `Round<'_, S>`; `Round::formats` does not exist.
>   `Nothing` and `Single` are `Plan<S>` for every `S`.
> - `File<S = Enabled>`: `File::new(path, Toml)` is a `File<Toml>` parsed with that format
>   whatever the extension; `File::<S>::by_extension(path)` checks that `S` claims the
>   extension. `Memory<S = Enabled>`: `Memory::new(Toml, text)` is a `Memory<Toml>`;
>   `Memory::tree(value)` is a `Memory<Nil>`.
> - `Files<N = Inherit>`: `Inherit` searches with the run's set; `.formats::<T>()` returns a
>   `Files<T>` and `.format(Toml)` a `Files<Toml>`, through the sealed `Narrowing` trait. A
>   profile of a narrowed root keeps the narrowing.

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md` (Sources and origins,
Plans and rounds, Layers and precedence, The manager boundary, Loading primitives, Errors,
Migration, The baseline, Implementation PRs item 5).

## Global Constraints

- Public paths follow the doc: sources and plans live under `aquifer::sources::`. The crate root
  re-exports only what the doc writes unqualified: `Files` and `FilePattern` (the adapter and the
  README example), plus `ConfigManagerBuilder` next to `ConfigManager`. These sit in one
  clearly marked `pub use` block, so the list is easy to trim.
- Hints stay for PR 6: no `Source::watch`, `Requests::watch` or `WatchHint::Dir`.
  `ConfigManager::sources()` keeps returning `&[PathBuf]`, and PR 6 moves it and the reloader to
  `Origin` together.
- No error message contains a resolved value. `Source` causes follow the `ProviderError` rule.
- The baseline tables are unchanged. Only `tests/baseline/harness.rs` changes.
- Tests in `<module>/tests.rs`; a file near 400 lines is split.

## Rulings

- **`ProfilePlan`, `Select` and `Selector` become `#[doc(hidden)] pub`, under
  `aquifer::sources`.** The baseline harness needs a profile plan over `(Toml,)` once
  `load_in_with_formats` is gone. The doc's harness is the adapter's plan on the builder, so the
  harness takes its final shape now. PR 7 un-hides these types and gates them behind `profiles`.
- **The engine returns `ConfigError`.** The legacy loaders now report an absent exact file as
  `MissingSource` instead of `Io { NotFound }`, as the doc says. This is breaking, so the title
  carries `!` and the CHANGELOG has a Changed entry.
- **A `Chain` starts `B` in the round after `A` returns `Done`,** so `B` sees `A`'s last
  layers in `merged`. `Plans` sequences its plans the same way.
- **`Read::probe` is `None` for a push.** A push is a probe layered at once, but the plan never
  sees the handle.

## Review Focus

- `previous` is per plan: in a `Chain`, `B`'s round 0 sees nothing of `A`'s reads. Tested.
- A stored chain resets its progress at round 0, so a reload runs `A` again. Tested.
- `layer_without` removes only a top-level key, from the merged copy only. Tested.
- `Files::format` on an exact file skips the extension check. A profile sibling inherits it.

---

### Task 1 (half A): Errors, engine features and deferred items

**Files:**
- `src/managed/mod.rs` (variants)
- `src/sources/{engine.rs, plan.rs, origin.rs, source.rs, files.rs}`
- `src/managed/discovery.rs` (no more `legacy_error`)
- the tests under `src/sources/tests/`
- `tests/baseline/harness.rs` (`failure`)

- [ ] **Step 1: Write the failing tests.**
  - `a_missing_required_source_is_missing_source`, `round_limit_is_a_config_error`,
    `a_foreign_probe_is_unknown_probe`;
  - `previous_lists_the_last_rounds_reads`, `merged_shows_earlier_layers`,
    `get_reads_a_typed_value_from_a_tree`, `layer_without_drops_a_top_level_key`;
  - `custom_origin_displays_kind_and_name`, `memory_labelled_and_tree`;
  - `file_new_parses_with_any_format`;
  - `files_formats_narrows_the_search`, `files_format_overrides_the_extension`.
- [ ] **Step 2:** Implement until green, then run `just test`. Measure the production diff.
- [ ] **Step 3:** `just fmt`, `just check`, commit `feat(sources)!: public sources and the
  engine API (#3)`.

### Task 2 (half B): Composition and the builder

**Files:**
- Create: `src/sources/compose.rs` (`Chain`, `Sources`, `BoxedPlan`, `Plans`, plus their tests)
  and `src/managed/builder.rs` (plus its tests)
- Modify:
  - `src/managed/{mod.rs, discovery.rs, source.rs, source/load.rs}`, `src/dirs/config.rs`,
    `src/lib.rs`;
  - the tests: `tests/{format_set.rs, baseline/harness.rs}`, `src/managed/discovery/tests.rs`;
  - `README.md`, `CHANGELOG.md`, and the design doc.

- [ ] **Step 1: Write the failing tests.**
  - `chain_runs_a_then_b`, `chain_scopes_previous_and_index`, `a_stored_chain_runs_again`;
  - `sources_requests_each_in_one_round`, `plans_run_in_order`;
  - `builder_layers_plans_in_order`, `builder_formats_choose_the_search`,
    `load_runs_one_plan`, `a_reload_reruns_the_stored_plan`.
- [ ] **Step 2:** Implement, move the callers onto the builder, and delete `load_in_with_formats`
  and `Discovery`.
- [ ] **Step 3:** Docs: precedence on `ConfigManager`, the README example, the CHANGELOG, and the
  design doc's Implementation PRs section.
- [ ] **Step 4:** `just fmt`, `just check`, commit `feat(sources): composition plans and the
  manager builder (#3, #4)`.
