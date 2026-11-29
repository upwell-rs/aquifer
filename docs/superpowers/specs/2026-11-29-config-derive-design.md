# Static config schema through `#[derive(Config)]` (aquifer#23)

## Intent

Editor tooling (completions, hovers, validation) needs every config type's full static shape:
fields, serde names, types, docs, defaults and declaration positions. Aquifer already has the
model (`ConfigProperties::{NAME, DEFAULTS, SCHEMA}`, `schema::ConfigSchema`), but nothing in
aquifer emits it: upwell's `#[config]` macro does, and a hand-written `ConfigProperties` falls
back to tracing serde, which loses docs, defaults and positions. Upwell tooling suffered from
exactly that. The schema must always be present and cost nothing at runtime (consts).

## Approaches

- **Port upwell's `#[config]` into a derive (chosen by the owner).** Its schema, defaults and
  serde-attribute reading map one-to-one onto aquifer's model; only the linkme registration,
  the `upwell =` root override and the wasm gate are upwell-specific and are dropped.
- Rejected: keep an attribute macro (a derive composes with `#[derive(Deserialize)]` and is the
  owner's ask); `schemars`/JSON Schema as the source of truth (loses aquifer's defaults and
  declaration positions, and is an export format, not the model).

## Design

- New proc-macro companion crate `crates/aquifer-macros` (`syn`, `quote`, `proc-macro2`,
  approved by the owner), the first entry under `crates/*`. Aquifer re-exports it as
  `aquifer::Config` behind a new default-on `derive` feature (adds API only).
- `#[derive(Config)]` on a struct or enum emits `impl ConfigProperties` (`NAME`, `DEFAULTS`,
  `SCHEMA`) and `impl DescribedValue`, all consts or plain fns.
- `#[config(...)]` is the only helper attribute, and the extension point for more:
  - container: `name = ".."` (defaults to the type name), `path = ".."`, `crate = path`
    (the aquifer root, for re-exporting crates such as upwell);
  - field: `default = ".."`, a template merged under the config (was `#[default = ".."]`, which
    rustc rejects outside unit enum variants whenever the type also derives `Default`);
  - variant: `default`, selecting the variant when the config names none (was `#[default]`).
  - An unknown key is a compile error naming the accepted keys for that position.
- The default path exists only with `path = ".."`: the derive then also implements a new
  `ConfigPath: ConfigProperties { const PATH: &'static str; }`. Path-free twins of the four
  path-taking APIs require it, so using one with a path-less type fails to compile:
  `ConfigBinding::declared::<T>()`, `ConfigManager::get_declared::<T>()`,
  `ConfigManager::with_declared::<T>()`, `Reloader::bind_declared::<T>()`.
- Behaviour otherwise as upwell's macro: serde `rename`/`rename_all`/`rename_all_fields`,
  `skip`/`skip_deserializing`, `flatten`, `transparent`, `default`, enum tagging
  (`tag`/`content`/`untagged`) are mirrored so schema names and default keys match what serde
  deserializes.

## Left to the builder (my calls)

- `cfg_attr` needs no special handling: rustc expands it before a derive sees the item.
- Generic types are rejected with a clear error (`ConfigProperties` needs `'static`,
  `DeserializeOwned` and `Send + Sync`, which a generic impl cannot promise); lift later if needed.
- One proc-macro crate, no separate `-core` library: its `proc_macro2` functions are unit-tested
  in place, and no second macro crate shares the logic yet.
- Aquifer's own tests use the derive for every config type (owner's ask): `aquifer-macros` is
  also a dev-dependency, `lib.rs` has `#[cfg(test)] extern crate self as aquifer;` so the
  generated `::aquifer::..` paths resolve in unit tests, and `crate::Config` is imported
  privately in test builds without `derive`, so the tests build in every feature combination.
  One hand-written `ConfigProperties` stays in `schema/tests.rs` to pin the traced fallback.
- `ConfigPath` carries `#[diagnostic::on_unimplemented]`, so a `*_declared` call on a path-less
  type says to add `#[config(path = "..")]`.
- The `_declared` APIs live in one new `managed/declared.rs` (`source.rs` is already 817 lines).
- Compile-fail cases are `trybuild` UI tests (approved with the proc-macro dependencies).

## Non-goals

Exporting a JSON Schema for editors (follow-up issue); upwell's `#[config]` becoming a wrapper
over this derive (#14).
