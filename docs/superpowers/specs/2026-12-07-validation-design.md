# Validation through vetter (#93)

## Why

A config can decode cleanly and still be wrong: a port of 0, an empty host, a pool whose `min` is
above its `max`. Today every application writes those checks by hand after `get_config`, and they
don't run on reload, so a bad edit goes live. #93 adds declarative validation that runs wherever
aquifer reads a typed config, reports every violation with its full config path, and keeps a
failing reload from replacing the live config.

The owner decided that the checking itself is [vetter](https://github.com/upwell-rs/vetter)'s job,
not an engine inside aquifer. Vetter 0.1.0 is released, so this is the integration.

## Goals

- Rules on a config type's fields (`range`, `length`, `non_empty`, `one_of`, …) and cross-field
  checks, in vetter's syntax.
- Every violation reported, each with its full path (`server.port`, `pools.web.max`).
- The same checks on load, on every typed read, and on reload staging. A reload that fails
  validation is rejected whole, and the previous config stays live.

## Non-goals and anti-goals

- **Not forced on anyone** (owner, 2026-12-07). Nothing is validated unless the type opts in, and
  the whole integration sits behind a feature that is off by default.
- No validation engine in aquifer; no second rule syntax.
- An error never quotes a config value. Vetter already holds to this.
- Not in this issue:
  - validators that need caller-held state (vetter's `Validate<C>` with a context);
  - async validators;
  - vetter's `regex` `pattern` rule (follow-up below);
  - naming the file a bad value came from. That needs per-key provenance, which `explain` brings,
    and `explain` is being built elsewhere.

## Approaches

- **A. Through the derive (chosen).** `#[config(validate)]` on a `#[derive(Config)]` type makes the
  derive expand vetter's rules as well. The existing reads then run them. Nothing new to call, and
  it is type-level, like the rest of the derive.
- **B. Separate entry points**, such as `get_validated::<T>()` and `bind_validated::<T>()`. The
  derive stays untouched, but every read gets a twin, and it is easy to call the unvalidated one by
  mistake.
- **C. Validators registered on the builder, per path.** Rejected: a runtime list of erased
  closures, which goes against the project's static-dispatch direction.

The owner picked A, on two conditions: validation is opt-in per type, and a feature flag gates it.

## Design

### What the user writes

```rust
#[derive(Config, Deserialize)]
#[config(validate)]
struct Server {
    #[validate(length(min = 1, max = 253))]
    host: String,
    #[validate(range(min = 1, max = 65535))]
    port: u16,
}
```

- **One derive.** The user writes no `#[derive(vetter::Validate)]` and needs no `vetter` in their
  own `Cargo.toml`.
- **How the derive expands it.** With `#[config(validate)]`, aquifer's derive calls
  `vetter_macros_core::expand_validate` on the same input, naming vetter as
  `<root>::__private::vetter`. vetter-macros-core is published for exactly this, and its docs name
  aquifer's derive.
- **Helper attributes.** `Config` declares `validate` as a helper attribute, so the field rules and
  vetter's container options (`#[validate(schema = …)]` cross-field checks, nested types) are
  written exactly as vetter documents them.
- **What happens without `#[config(validate)]`.** `#[validate(..)]` attributes are inert, and
  nothing is checked. The user can still derive vetter's `Validate` themselves for their own use.
- **Deriving both.** Deriving `vetter::Validate` as well on a `#[config(validate)]` type is a
  duplicate-impl error. The docs say to use one or the other.

### The `Config` hook

`Config` gains one defaulted method:

```rust
fn validate(&self) -> Result<(), Invalid> { Ok(()) }
```

- **Who overrides it.** The derive overrides it under `#[config(validate)]`: it runs vetter's
  `validate_all()` and converts the result. A hand-written `impl Config` may override it with any
  check, so the hook doesn't depend on vetter.
- **Always present.** It is a defaulted method, so it exists with or without the feature and
  doesn't change the trait's shape between feature sets.
- **`Invalid`** is aquifer's own erased list of violations, so vetter's types don't appear in
  aquifer's public API. Each violation carries:
  - its path within the type;
  - the rule's name (`range`, `length`, …);
  - the message vetter displays, which never contains the value.
- **Why erase (my call).** Vetter's `ValidationErrors<E>` is generic over the type's error set, and
  aquifer's `ConfigError` is a single opaque type. Code that needs vetter's typed codes can call
  vetter directly on the decoded value.

### Where it runs

- **Where:** right after a typed read decodes the value, where the base defaults check of #88 runs
  (`config_with_snapshot`). That covers `get_config`, `get_declared`, `Reloader::bind`,
  `bind_declared` and reload staging.
- **When:** once per typed pass. A snapshot that matches a pass already validated is not checked
  again.
- **The error:** a failure is the new `ConfigErrorKind::Invalid { path, type_name, violations }`.
  Each violation's path is the binding path joined with vetter's, so `port` under binding `server`
  reads `server.port`, and `items[3].name` stays indexed.
- **The message:** the error's `Display` lists every violation, one per line, in vetter's order.
- **On reload:** a failing typed pass fails staging, so the reload is rejected and the live
  config stays.
- **With #90:** when the `finish` hook lands, it runs before `validate`, so validation sees the
  finished value.

### Feature and dependencies

- **aquifer:**
  - feature `validate = ["derive", "dep:vetter", "aquifer-macros/validate"]`;
  - dependency `vetter = { version = "0.1", default-features = false, optional = true }`, which
    is the runtime crate only (aquifer's derive does the expanding);
  - `#[doc(hidden)] pub use vetter;` under `__private`, for the generated paths.
- **aquifer-macros:**
  - feature `validate = ["dep:vetter-macros-core"]`;
  - optional dependency `vetter-macros-core = "0.1"`.
- **Without the feature:** `#[config(validate)]` is a compile error, spanned on the attribute, that
  says to enable aquifer's `validate` feature. That is the same pattern `defaults!` uses for format
  features.
- **The gates:** `validate` goes into every gate list (justfile, CI matrix and `GATE_FEATURES`, the
  `cargo lint` alias, docs.rs), as `embed` did.
- **`serde-blanket`:** independent of validation. The hook sits on `Config`, not `Codec`.
- **`deny`:** vetter, without `regex`, adds no new third-party crates beyond what aquifer already
  uses. This is to be confirmed by `cargo deny` in the implementation.

### Follow-ups

- **The `pattern` rule.** An aquifer `validate-regex` feature would forward to `vetter/regex` and
  `vetter-macros-core/regex`.
- **Context validators** (`Validate<C>`). The manager would hold a context value given to the
  builder.
- **Naming the source** of each violation, once `explain` brings per-key provenance.

## Delivery

- **Base:** the implementation stacks on #88's stack (#97). It touches the same derive and the
  same typed-read path (`config_with_snapshot`).
- **Size:** about 400–600 production lines, so one PR.
- **Tests:**
  - **Derive:** expansion with and without `#[config(validate)]`, plus a trybuild case for the
    feature-off error.
  - **End to end:**
    - every violation is reported, with the binding prefix;
    - nested types and an `Option<Nested>`;
    - a cross-field `schema` check;
    - a hand-written `Config::validate`;
    - a reload that fails validation keeps the previous config;
    - a type without the attribute is never checked.

## Left to the builder

- `Invalid`'s exact API (iterator, `len`) and its `Display` layout.
- How the derive joins its own expansion with vetter-macros-core's errors.
- Test names.
