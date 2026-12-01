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
- `with_directories(&dirs)` and `DirectoriesResolver::from(&dirs)` register the
  `${@<label>}` namespace of a `Directories` on any manager (#20).
- `ProviderError` (`NotFound`, `Auth`, `Timeout`, `Unavailable`, each with an optional typed
  cause), `TemplateErrorKind::{Provider, Syntax}` and `ConfigError::Provider` (#10).

- Pluggable reload triggers (#7). `Trigger` and `Watcher` push reload requests through the
  cloneable `ReloadRequests` handle, so one implementation (a timer, an admin endpoint, a
  polling watcher) runs under every driver. `ReloadDriver` runs a target's reloads one at a
  time on its own thread with only `std`: a burst of requests leaves one pending reload, a
  request during a reload causes exactly one more, a panicking reload is contained
  (`catch_unwind`) and logged without its payload, and watchers are re-armed with the
  target's `watch_hints()` after every reload attempt, committed, failed or panicked, with
  one follow-up reload when they changed after a commit or a failure, so a file created
  before the watcher holds its new hint, such as a missing include, is still read. Only
  changed hints follow up, so a broken config cannot loop; a panic never does.
  Debounce belongs to the registration: 250 ms by default for watchers, none for triggers.
  Starting returns a `#[must_use]` `DriverHandle` (`requests`, `rearm`, `stop`); dropping it
  stops everything. Also `WatchHint`, `AsyncReloadTarget` and the `#[non_exhaustive]`
  `TriggerError`, which `start` returns loudly.
- `watch` feature: `watch::NotifyWatcher` (the `notify` crate, native or polling backend) and
  `Reloader::watch()`, which reloads on file changes with no async runtime. It watches a
  file's directory, or its nearest existing ancestor, and ignores unrelated files next to it.
  When a directory on the way to a hinted file appears, the watcher asks the driver to re-arm
  through `ReloadRequests::rearm()`, so its watch moves into the new directory even though the
  hints did not change.
- `tokio` feature: `aquifer::tokio::{ReloadDriver, DriverHandle, Sighup}`. The driver takes a
  synchronous target (run with `spawn_blocking`) or an `AsyncReloadTarget` (`new_async`), runs
  each reload in its own task, and stops gracefully with `handle.stop().await`. `Sighup`
  reloads on `SIGHUP` and exists on Unix only.

- Static format sets (#2). A `Format` is a stateless type with an open `FormatId`
  (`FormatId::new("json5")`), the `EXTENSIONS` it claims and an associated `parse`. Formats
  compose into a `FormatSet`: `Cons<MyFormat, Enabled>`, `Nil`, a tuple of up to six, or a
  single format as a set of one. A file's format is chosen statically, by recursing through
  the set's types (`FormatSet::parse_by_extension`); there is no runtime list of formats. An
  earlier format wins an extension that a later one also claims, and `FormatSet::extensions()`
  lists the search order with each extension once. `Enabled` lists every built-in format whose
  feature is on, `Toml` then `Yaml`, so a set built on it compiles under every combination of
  features. `ConfigManager<S>`, `Reloader<S>` and `StagedReload<S>` load and reload with any
  set and default to `Enabled`; `ConfigManager<Toml>` reads TOML alone, and
  `ConfigManager::<Cons<MyFormat, Enabled>>` puts a custom format first.
- JSON, JSON5 and RON formats, and a SIMD JSON parser, each behind its own feature, off by
  default (#2): `json` adds `Json` (`.json`, via `serde_json`), `json5` adds `Json5` (`.json5`),
  `ron` adds `Ron` (`.ron`), and `sonic-rs` adds `SonicJson` (`.json`, via `sonic-rs`). Each
  joins `Enabled`, in the order `Toml`, `Yaml`, `SonicJson`, `Json`, `Json5`, `Ron`, so with
  both `sonic-rs` and `json` on, `.json` files parse with `sonic-rs`. A syntax error keeps the
  parser's typed error as its source.
- `Enabled` is built from every active format feature. With exactly one on, it is that format
  itself, so with the default features `ConfigManager` and `ConfigManager<Toml>` are the same
  type; with two or more, it is a `Cons` list ending in the last one. To pick a specific
  format, name it, as in `ConfigManager<Toml>` (#2).
- The `aquifer::sources` module (#3). Formats stay types throughout: every plan is a
  `Plan<S: FormatSet = Enabled>` run with the manager's set, and a file's format is picked
  through that set statically.
  - Sources: the `Source` trait (also for `Arc<T>`), `File<S = Enabled>` (`File::new(path,
    Toml)` parses with one format whatever the extension, `File::<S>::by_extension(path)` with
    the format of `S` claiming it, `optional`), `Memory<S = Enabled>` (`Memory::new(Toml,
    text)`, `labelled`, and `Memory::tree(value)`, a `Memory<Nil>`), `Origin` (`File`,
    `Memory`, `Custom`) and `Presence`.
  - Plans: the `Plan<S>` trait with `Round<'_, S>` (`index`, `phase`, `merged`, `previous`,
    `resolve`, `get`), `Requests` (`push`, `probe`, `layer`, `layer_without`), `Read`,
    `Probe`, `Phase` and `Flow`; `Nothing` and `Single`, plans under every set.
  - `Files<N = Inherit>`: every `<dir>/<base>.<ext>` the run's set claims (`new`), a file a
    `FilePattern` names beside a base (`named`), or one required file (`exact`).
    `formats::<T>()` narrows a search to the set `T` as a type (`Files<T>`), whatever set
    the manager reads with, and `format(Toml)` parses with one format (`Files<Toml>`).
    `FilePattern` maps a name to a file stem with `{base}` and `{name}`; `PatternError` and
    `InvalidName` report bad templates and names.
  - `ConfigError::{MissingSource, Source, RoundLimit, UnknownProbe}`.
- Composable loading (#3, #4). `ConfigManager::load(plan)` and `ConfigManager::builder()`
  (`ConfigManagerBuilder<P, S = Enabled>`: `plan`, `source`, `formats::<T>()`, `resolvers`,
  `resolver`, `directories` with `dirs`, `load`) run plans in builder order, so a later plan
  wins. `formats::<T>()` changes the builder's set as a type, and `load` makes a
  `ConfigManager<S>`, which keeps its plan and runs it again with `S` at every reload.
  `Chain`, `Sources`, `Plans<S = Enabled>` and `BoxedPlan<S = Enabled>` compose plans; only
  the plan is erased in a `BoxedPlan`, never the set.
- Watch hints from plans (#3, #7). `Source::watch` says what to watch for a source (a `File`
  is watched whether or not it exists), `Requests::watch` adds what a plan looked at itself,
  and `WatchHint::Dir` names a directory whose listing matters, which `NotifyWatcher` watches
  directly. `ConfigManager::watch_hints()` and `Reloader::watch_hints()` list them. A
  reloader now watches every file its plan requested, present or not, so an optional file
  created after load triggers a reload. A failed reload's hints are watched beside the
  committed ones until a reload commits, so creating the file a reload missed triggers the
  next one.
- `profiles` feature (off by default): `ProfilePlan`, `Select` and `Selector`, also at the
  crate root (#4). A `ProfilePlan` loads a root `Files`, then the optional files of each
  selected profile beside it, named by a `FilePattern` such as `"{base}-{name}"`; a later
  profile wins. `Selector::Given` names are verbatim, `Selector::Env` reads a
  comma-separated key through the resolver chain, and `Selector::BaseKey` reads a property
  of the root file alone (a string or an array of strings). `Select::first` takes the first
  selector that yields a name (#4's CLI, then environment, then base key), `Select::all`
  merges every selector's names, lower priority first, and `Select::given` is exactly the
  given names. `environment(selectors)` replaces the root's base name, such as `dev.toml`
  for `APP_ENV=dev`. The selection is made at load and kept by every reload, unless
  `reselect_on_reload()` is set. `ProfilePlan<N = Inherit>` takes its root's narrowing, so
  its profiles are searched with the run's set, or with the set a `Files::formats::<T>()`
  root narrows to.
- `ConfigError::InvalidSelection { key, reason }` and `SelectionError`: an invalid profile or
  environment name, a profile that names the root file, a base key that is not a list, an
  environment with no file or more than one name, or a base key selecting the environment.
  The message names the selector key and the entry's position, never the name (#4).
- `ProfilePlan::includes(key)` and `include_depth(depth)` (#4): every file a `ProfilePlan`
  loads may list other files under `key`, a name or an array of names mapped through the
  plan's `FilePattern`, so `include = ["redis"]` in `dev.toml` with `"{base}.{name}"` loads
  `dev.redis.toml`. An include is a dependency, merged below the file that lists it, and must
  exist. The root's group loads first, then one group per profile, each the profile's
  include closure in depth-first post-order, so a file two profiles include merges again in
  the later one's group. The key is removed from the merged tree. Includes nest at most 8
  levels deep by default and at most 32 when raised (a larger depth is clamped, so a chain
  too deep fails as `TooDeep`, never `RoundLimit`), and one load includes at most 256 files. Every candidate of every
  include is watched, present or not.
- `ConfigError::Include { origin, reason }` and `IncludeError`: an include with no file (with
  the extensions searched), an invalid name, a key that is not a list, a cycle (including
  one back to the root, with the files along it), or the depth or count cap passed. `origin`
  is the including file.

### Changed

- **Breaking:** the reload triggers are pluggable and the core no longer depends on tokio
  (#7). `ReloadTarget` is now synchronous, which `Reloader` implements, and
  `AsyncReloadTarget` is its async twin; `ReloadTarget::sources()` became `watch_hints()`,
  and neither trait needs `Clone` any more. `spawn_reload_triggers(target, triggers)` became
  `aquifer::tokio::ReloadDriver::new_async(target).trigger(Sighup::new())
  .watcher(NotifyWatcher::new()).start()?` and `stop_reload_triggers(handles).await` became
  `handle.stop().await` (graceful: a reload in progress finishes first). `tokio` is an
  optional dependency, without its `full` feature set.
- **Breaking:** `Resolver::resolve` and `ResolverChain::resolve` return
  `Result<Option<Cow<str>>, ProviderError>`. `Ok(None)` still falls through to the next
  resolver and the placeholder default; an `Err` stops the chain and is never replaced by the
  default (#10).
- TOML and YAML syntax errors keep the parser's typed error as their source instead of a
  string, and trigger reload outcomes keep their typed errors (#10).
- Aquifer is licensed under MIT OR Apache-2.0 instead of MIT alone; both texts ship with
  each crate.

- **Breaking:** `Format` is `{ ID: FormatId, EXTENSIONS, parse }` instead of
  `{ ID, parsers() }`, and `ConfigManager<S = Enabled>` takes a `FormatSet`. `Toml` and `Yaml`
  live in the feature-gated `format::toml` and `format::yaml` (still re-exported as
  `aquifer::Toml` and `aquifer::Yaml`) and parse with `Toml::parse(text)` and
  `Yaml::parse(text)`. `Reloader` and `StagedReload` keep the manager's set as a type
  parameter (`Reloader<S = Enabled>`), so a reload re-reads with the set the manager was
  loaded with; `Reloader::new` takes a `ConfigManager<S>` and returns a `Reloader<S>` (#2).
- **Breaking:** a required config source that is absent, such as a missing exact file,
  fails with the new `ConfigError::MissingSource { origin }` instead of `ConfigError::Io` with
  `NotFound`. `ConfigError::Parse` reports an `origin: Origin` instead of a `path`; an
  in-memory document still reports `<in-memory>`. To migrate, match `MissingSource` where
  you matched a not-found `Io`, and read `origin.path()` where you read `path` (#3).
- **Breaking:** `ConfigManager::sources()` returns `&[Origin]` and `Reloader::sources()`
  returns `Vec<Origin>` instead of file paths: one origin per merged layer, in merge order. An
  in-memory document now appears as `Origin::Memory("<in-memory>")` instead of being left out.
  To migrate, read `origin.path()` where you read a path (#3).
- **Breaking:** a profile name must match `[A-Za-z0-9_-][A-Za-z0-9_.-]*`. A name that does
  not (one with a `/`, a space, a leading `.`, or an empty one) fails the load with
  `ConfigError::InvalidSelection { key, reason: InvalidName { position } }` instead of being
  joined into a file path, so a profile can no longer read a file outside its base's
  directory (#3, #4).

### Removed

- **Breaking:** `ConfigManager` no longer records triggers: `ReloadTriggers`,
  `reload_on_sighup`, `watch_config`, `config_reload_debounce` and `triggers()` are removed.
  Start a driver instead; the handle it returns owns the triggers (#7).
- Every `upwell-*` dependency and `linkme`. The DI integration (`Cfg<T>`, `ConfigStore`,
  `ConfigReloader`, reload hooks, `CONFIG_BINDINGS`/`auto_discover`, condition facts and
  `condition::resolve`, `load_from` over `DirectoriesManager`) stays in upwell-config (#1).
- The `di-check` feature, and the reloader's `catch_unwind` and poisoned-mutex recovery
  (#6).

- **Breaking:** the closed `FormatId` enum, `ConfigManager::format()`, and the public
  `format::toml::{from_str, from_toml}` and `format::yaml::{from_str, from_yaml}`; use
  `Toml::parse` and `Yaml::parse` (#2).
- **Breaking:** the `Dynamic` format and `ConfigManager::into_dynamic`. The default set is
  `Enabled`, and a manager keeps its set instead of erasing it (#2).
- **Breaking:** the loaders `load_in`, `load_in_with_resolvers`, `load_in_explicit`,
  `load_file`, `load_from` and `load_from_with_resolvers`, whose directory loaders consulted
  `UPWELL_PROFILES` (#3, #4). Load with `ConfigManager::load(plan)` or
  `ConfigManager::builder()` instead: `Files::new(dir, "application")` for a directory and
  `Files::exact(path)` for one file, or, with the `profiles` feature,
  `ProfilePlan::new(files, FilePattern::new("{base}-{name}")?)` with
  `.profiles(Select::given(profiles))` for explicit profiles or
  `.profiles(Select::all([Selector::Given(profiles), Selector::Env("UPWELL_PROFILES".into())]))`
  for `load_in`'s. A manager of another set than `Enabled` comes from
  `builder().formats::<Toml>()`. Pass a resolver chain with `builder().resolvers(chain)`, and
  a `Directories` with `builder().directories(&dirs)` and `Files::new(dirs.config_dir(), ..)`.

### Fixed

- A burst of file events queues at most one pending reload instead of filling an unbounded
  channel (#7).
- A reload reads what a fresh load would: it repeats the load's file search with the profile
  selection frozen at load, instead of replaying the files found at load. A profile file
  created after load is now read (#17), and a deleted optional file is skipped instead of
  failing every reload (#18); an exact file stays required. Reloading a `from_str`
  manager keeps its document instead of emptying the tree. `Reloader::sources`
  reports the files of the committed tree.
- Aquifer builds without default features: `Toml` and the `toml` entry of `Enabled` are
  gated on the `toml` feature. `ConfigManager::from_str` returns
  `ConfigError::UnsupportedFormat` instead of panicking when the set has no format, as
  `Enabled` has with no format feature. CI lints and tests with no features and with each
  feature on its own (#25).
