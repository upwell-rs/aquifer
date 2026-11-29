# Application directories with a static layout choice (aquifer#20)

## Intent

Any application can locate its config, data, cache, state, runtime and tmp directories and
reference them as `${@config}`, `${@runtime}`, ... without upwell. The application picks the
layout **at the type level** (static dispatch, no runtime strategy value): the platform-native
layout, or XDG on every platform. Upwell's `upwell-dirs` becomes a thin layer over this in #14.

## Approaches

- **A. `etcetera` only (chosen by the owner).** Its native strategy (Known Folders on Windows,
  `~/Library` on Apple, XDG elsewhere) and its forced-XDG strategy cover both layouts; it pulls
  only `cfg-if` (+ `windows-sys` on Windows). Cost: native paths can differ slightly from
  `directories` (upwell today), e.g. Apple bundle ids lowercase the author.
- B. `directories` for native, `etcetera` for XDG: identical native paths to upwell, two crates.
- Rejected: a runtime strategy enum (the owner asked for static dispatch); features selecting the
  layout (features must only add API, and two features would be mutually exclusive).

## Design

Behind a default-on `dirs` feature (adds API only). Dependencies: `etcetera`, `libc` (unix,
`geteuid`), `windows-sys` (windows ACLs), all optional under `dirs`.

```rust
pub enum DirKind { Config, Data, Cache, State, Runtime, Tmp }   // label(), is_private(), ALL

pub trait Layout {                       // open: apps may supply their own
    fn config(&self) -> PathBuf;
    fn data(&self) -> PathBuf;
    fn cache(&self) -> PathBuf;
    fn state(&self) -> Option<PathBuf> { None }    // None -> data
    fn runtime(&self) -> Option<PathBuf> { None }  // None -> cache, with a warning
    fn tmp(&self) -> PathBuf { std::env::temp_dir() }
    fn secure_root(&self) -> Option<&Path> { None } // also secured by ensure()
}
pub trait AppLayout: Layout + Sized {    // layouts built from project metadata
    fn from_project(qualifier: &str, organization: &str, application: &str)
        -> Result<Self, DirectoriesError>;
}
pub struct Native; pub struct Xdg; pub struct Rooted;   // wrap etcetera / a root path

pub struct Directories<L = Native> { .. }               // paths resolved once in new()
Directories::<Xdg>::for_app("myapp")?;                  // L: AppLayout
Directories::<Native>::from_project("org", "Acme", "My App")?;
Directories::from_path(root);                           // Directories<Rooted>
Directories::new(custom_layout);
dirs.path(DirKind::Runtime); dirs.config_dir(); dirs.entries(); dirs.resolver();
dirs.ensure(DirKind::State)? -> EnsuredDir               // Deref<Target = Path>
```

- `Rooted` puts every kind (tmp included) at `<root>/<label>` and secures `<root>`.
- `DirectoriesError { NoHome, InvalidApplication(String) }`: an empty application name, `.`,
  `..`, or one containing a path separator is rejected (it would make `ensure` act on the
  shared `~/.config` itself, or escape it).
- `ensure` is ported from upwell-dirs unchanged in behaviour: private kinds (all but tmp) are
  created `0700` on unix, refusing symlinked targets, foreign owners, group/other-writable
  targets (without chmod-ing them), ancestors another user owns (even sticky ones; found in review)
  and unsafe writable ancestors, walking a relative path from the root; on Windows a private DACL is
  applied and verified, and the returned `EnsuredDir` keeps every component open without
  `FILE_SHARE_DELETE` until dropped (replacing upwell's `Mutex` inside `Dir`); after the walk
  every held component must still be no reparse point and its path must still open the same
  file id, so a junction planted mid-walk is caught (found in review). Paths with an embedded
  NUL are rejected. Tmp is `create_dir_all`, after the layout's secure root is secured.
- Tracing target `aquifer`. The `${@label}` resolver stays ungated in `managed/dirs.rs`.
- Config over directories (asked for by the owner in review): `From<&Directories<L>> for
  DirectoriesResolver`, `ConfigManager::with_directories(&dirs)` and
  `ConfigManager::load_from(&dirs, profiles)` / `load_from_with_resolvers`, which load from
  `dirs.config_dir()` like `load_in` and register the `${@label}` namespace last.
- FFI: every libc and windows-sys call sits in a cfg-gated `private/{unix,windows}/sys.rs` of
  thin safe wrappers with owned handles and allocations (the only `allow(unsafe_code)` in the
  crate); the checks and the component walk are safe code in `private/{unix,windows}/mod.rs`.

## Non-goals

Typed `Dir<K>` markers and DI injectables (upwell, #14).

## Left to the builder (my calls)

Module split under `src/dirs/`. Clippy and the tests run on Linux, macOS and Windows (the
owner asked for all three), so each native layout and the ported ACL code is checked where it
compiles; aquifer CI was Ubuntu-only.
