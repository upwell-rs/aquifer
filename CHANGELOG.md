# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `Reloader`, `Live<T>` and `StagedReload`: a framework-free live reloader. Stage a reload,
  inspect what changed, and commit atomically; a commit that raced another commit or a new
  binding fails with `ReloadError::Stale` and publishes nothing (#1).
- `ResolvedConfig::deserialize`, `DirectoriesResolver::from_entries`, and
  `schema::{SourceLocation, ItemLocation}`.
- `dirs::Directories<L>` (default-on `dirs` feature): an application's config, data, cache,
  state, runtime and tmp directories through a layout chosen by type: `Native`, `Xdg` on
  every platform, or `Rooted` under one path. `ensure` creates private directories (ported
  from upwell-dirs) and `resolver()` answers `${@<label>}` (#20).
- `ConfigPath`, a config type's declared property path, and its path-free twins
  `ConfigBinding::declared`, `ConfigManager::{get_declared, with_declared}` and
  `Reloader::bind_declared` (#23).
- `#[derive(Config)]` (default-on `derive` feature, from the new `aquifer-macros` crate):
  implements `ConfigProperties` with the type's full static schema (serde names, types, docs,
  defaults, declaration positions) and defaults as constants. `#[config(..)]` is its only
  helper attribute: `name`, `path` (implements `ConfigPath`) and `crate` on the type,
  `default = ".."` on a field, `default` on a variant (#23).
- `ConfigManager::load_from(&dirs, profiles)` and `load_from_with_resolvers` load from a
  `Directories` config directory with `${@<label>}` registered; `with_directories(&dirs)`
  and `DirectoriesResolver::from(&dirs)` register the namespace on any manager (#20).

- `ProviderError` (`NotFound`, `Auth`, `Timeout`, `Unavailable`, each with an optional typed
  cause), `TemplateErrorKind::{Provider, Syntax}` and `ConfigError::Provider` (#10).

### Changed

- **Breaking:** `Resolver::resolve` and `ResolverChain::resolve` return
  `Result<Option<Cow<str>>, ProviderError>`. `Ok(None)` still falls through to the next
  resolver and the placeholder default; an `Err` stops the chain and is never replaced by the
  default (#10).
- TOML and YAML syntax errors keep the parser's typed error as their source instead of a
  string, and trigger reload outcomes keep their typed errors (#10).

### Removed

- Every `upwell-*` dependency and `linkme`. The DI integration (`Cfg<T>`, `ConfigStore`,
  `ConfigReloader`, reload hooks, `CONFIG_BINDINGS`/`auto_discover`, condition facts and
  `condition::resolve`, `load_from` over `DirectoriesManager`) stays in upwell-config (#1).
- The `di-check` feature, and the reloader's `catch_unwind` and poisoned-mutex recovery
  (#6). The trigger tasks still isolate panics until they move to `aquifer-tokio` (#7).

### Fixed

- A reload reads what a fresh load would: it repeats the load's file search with the profile
  selection frozen at load, instead of replaying the files found at load. A profile file
  created after load is now read (#17), and a deleted optional file is skipped instead of
  failing every reload (#18); an exact `load_file` base stays required. Reloading a
  `from_str` manager keeps its document instead of emptying the tree. `Reloader::sources`
  reports the files of the committed tree.
- Aquifer builds without default features: `Toml` and the `toml` entry of `Dynamic` are
  gated on the `toml` feature. `ConfigManager::from_str` returns
  `ConfigError::UnsupportedFormat` instead of panicking when the format has no parser, as
  `Dynamic` has with no format feature. CI lints and tests with no features and with each
  feature on its own (#25).

## 0.19.0 - 2026-07-21

### Added

- *(di)* add provider ordering and deferred primitives

## 0.16.0 - 2026-07-17

### Fixed

- *(runtime)* harden lifecycle, reloads, and filesystem safety ([#85](https://github.com/upwell-rs/upwell/pull/85))

## 0.12.0 - 2026-07-08

### Fixed

- *(review)* address PR #65 review findings

### Other

- Added docs to all crates

## 0.7.0 - 2026-06-30

### Other

- Feature/protocol agnostic ([#20](https://github.com/upwell-rs/upwell/pull/20))

## 0.5.0 - 2026-06-25

### Other

- manager owns the config registry and seeds all defaults (fixes cross-path default references) ([#12](https://github.com/upwell-rs/upwell/pull/12))

## 0.4.0 - 2026-06-25

### Other

- directory-namespace ergonomics + tagged-enum defaults ([#10](https://github.com/upwell-rs/upwell/pull/10))

## 0.3.0 - 2026-06-25

### Added

- *(config)* select a default enum variant with #[default] ([#8](https://github.com/upwell-rs/upwell/pull/8))

## 0.2.0 - 2026-06-25

### Other

- directory namespace, templated field defaults, enum support, app errors & unified logging ([#6](https://github.com/upwell-rs/upwell/pull/6))

## 0.1.1 - 2026-06-24

### Other

- release v0.1.0

## 0.1.0 - 2026-06-24

### Other

- add crate metadata and internal dep versions for publishing
- renamed the project to upwell
- Address PR #1 review: correct parse-error variant and cap resolution depth
- Add configuration system and application directories
