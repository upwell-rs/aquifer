# Standalone core and generic live reloader (aquifer#1)

## Goal

Aquifer builds, tests and publishes with no `upwell-*` dependency, and any application can
hot-reload typed config without a DI container. Upwell keeps its DI integration
(`Cfg<T>`, `ConfigStore`, reload hooks, `#[config]` discovery, conditions) and rebuilds it on
aquifer's public API in aquifer#14.

## Boundary

| Stays in aquifer | Leaves (stays in upwell-config until #14) |
|---|---|
| value, parse, resolve, de, format, error, defaults | `Cfg<T>`, `CfgNext`, `ConfigStore`, `ContainerConfigExt` |
| `ConfigManager` loading, `get`, `get_config`, overlays | `ConfigReloader`, `StagedReload`, hooks, slots, `ReloadableConfig` |
| `ConfigProperties` (`NAME`, `DEFAULTS`, `SCHEMA`), `ConfigDefaults` | `ConfigProperties::bind` / `slot`, `SlotThunk` |
| schema, with aquifer-owned source locations | `CONFIG_BINDINGS` (linkme), `auto_discover`, `ConfigBindingDescriptor` |
| `ResolvedConfig` and `ConfigManager` rendering of a subtree | `condition::resolve`, `ConditionFacts`, `BindingFacts`, `ConditionFactSource` |
| `DirectoriesResolver::from_entries` | `DirectoriesResolver::from_manager`, `load_from*` over `DirectoriesManager` |
| reload triggers (`ReloadTarget`, SIGHUP, file watch) — become pluggable triggers and drivers in #7 (see the 2026-11-30 triggers design) | |
| **new:** `Reloader`, `Live<T>`, `StagedReload` | |

`ConfigBinding` survives only as the defaults-seeding record (`path` + `DefaultSpec`);
`with_config::<T>(path)` keeps seeding defaults. A directories type with a selectable backend
is aquifer#20.

### Replacement types

- `schema::SourceLocation { file: &'static str, line: u32, column: u32 }` (with `UNKNOWN`)
  replaces `upwell_core::DescriptorSource`; `schema::ItemLocation { location, module_path, item }`
  replaces `ItemSource`. Same fields, so upwell's macros switch paths only.
- Tracing target `upwell::config` becomes `aquifer`.

## The reloader

```rust
let reloader = Reloader::new(manager);                 // Clone, Send + Sync
let server: Live<Server> = reloader.bind("server")?;   // T: ConfigProperties
server.get();                                          // Arc<Server>, lock-free load

let staged = reloader.stage()?;                        // or stage_with(&overlay)
staged.is_empty();
staged.changed();                                      // &[Changed { path, type_name }]
staged.value::<Server>("server");                      // Option<Arc<Server>>: candidate or current
staged.get::<U>("any.path");                           // Result<U, ConfigError> from the candidate tree
staged.commit()?;                                      // or drop it to abort
reloader.reload()?;                                    // stage + commit, re-staging on Stale
reloader.generation();                                 // committed reloads so far
reloader.get::<U>(path);                               // read the committed tree
```

### State and concurrency

- One `ArcSwap<State>` holds `{ root, generation, bindings }`. The `ConfigManager` (sources,
  format, resolvers, defaults records) is immutable after `Reloader::new` and shared by `Arc`.
- `bind` deserializes against the current root and appends the binding with an `rcu` on the
  state, so registration is lock-free.
- Each binding's committed record (`Published<T>`) lives in `State`, and `stage` diffs
  against the record of the state it read, never against the `Live` cell, which lags the
  state while a commit is still publishing.
- `stage` records the `Arc<State>` it read. `commit` does a pointer compare-and-swap from that
  state to the new one; if anything committed or bound in between, it fails with
  `ReloadError::Stale` and publishes nothing.
- Each `Live<T>` cell holds `{ generation, value, snapshot }`. Publishing after a successful
  swap only replaces a cell whose generation is lower, so two back-to-back commits can never
  leave an older value published last.
- No mutex, no poisoning recovery, no `catch_unwind`, no tokio lock (closes aquifer#6). A
  panicking `Deserialize` impl unwinds to the caller of `stage`; nothing was published.

### Change detection (unchanged semantics)

A binding is changed when its raw subtree differs from the committed snapshot, or a
placeholder its last deserialization consumed now resolves to a different value. Changed
bindings are deserialized during `stage`; a failure is `ReloadError::Bind { path, type_name,
source }` and aborts the whole stage.

### Re-read semantics

`stage` re-reads exactly the sources retained at load, in order, then the overlay, then
defaults. Both quirks pinned by the baseline (#17, #18) are preserved; this change does not fix
them.

*Superseded by the #17/#18 fix:* `stage` repeats the load's file search (the private
`managed::discovery::Discovery`, a precursor of #3's plans) with the profile selection frozen,
so it reads what a fresh load would. The reloader's committed state records the files it was
read from, and `Reloader::sources` reports them.

## Errors

`ReloadError { Load(ConfigError), Bind { .. }, Stale }`. Typed provider errors (aquifer#10) are
a separate change.

## Dependencies after the change

Removed: `upwell-core`, `upwell-di`, `upwell-dirs`, `upwell-hooks`, `linkme`. `publish = false`
is dropped. tokio and notify remain only for the triggers until #7, where they become the optional `tokio` and `watch` features.

## Tests

- `tests/baseline/harness.rs` drives `Reloader` and `Live<Tree>`; every table and both quirk
  tests pass unchanged.
- New reloader tests: bind reads the current value; unchanged reload stages nothing; an
  unrelated edit leaves a binding unchanged; a placeholder dependency change marks a binding
  changed; a bind failure aborts the stage and publishes nothing; a stale commit fails and
  publishes nothing; two commits never publish an older value last; `reload()` advances
  `generation()`.
- Unit tests of deleted DI code are deleted with it (they remain in upwell-config).
