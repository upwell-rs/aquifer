# Layers, sources and plans (aquifer#2, #3, #4)

Status: implemented by stack #50 and reworked onto the static format set after the owner's
review of the stack (2026-12-01). The API sections below describe the reworked stack; the
binding decisions are under [How formats compose](#3-how-formats-compose-and-how-f-goes-away).

## Intent

Today aquifer decides how configuration files are found. Several things are hard-coded:

- the base name `application`;
- the `application-<profile>` siblings;
- the `UPWELL_PROFILES` variable;
- the set of formats, which is also a type parameter on `ConfigManager<F>`.

That is upwell's convention, living in a crate that must stay usable by projects that have never
heard of upwell.

This design moves those decisions to the application:

- The core reads **sources** in the order a **plan** asks for them, and merges them into one tree.
- aquifer ships the generic loading primitives:
  - a directory and a base name (`Files`);
  - a `FilePattern` that maps a name to a file;
  - a static, feature-built set of formats that decides which extensions are searched.
- Upwell's convention becomes one configuration of those primitives, built by upwell's adapter
  (aquifer#14).
- An application that wants no profiles composes a plan without them and pays nothing for them:
  no variable lookup, no probing, and, with the `profiles` feature off, no code.

Three issues define this loading model and depend on each other, so they are designed together:

- **#2** opens the format identifier, composes formats as a static set
  (`Cons<MyFormat, Enabled>`), and lets each source carry its parser.
- **#3** introduces sources, layers and plans, and replaces the `F` type parameter with the
  format set `S`, which defaults to `Enabled`.
- **#4** provides `ProfilePlan` behind the `profiles` feature: a root file (optionally chosen
  by an environment), ordered profiles, and includes that form a directed acyclic graph.

## Goals

- **The upwell adapter (aquifer#14) reproduces today's behaviour exactly, from public pieces
  only.** That covers `application`, `application-<profile>`, `UPWELL_PROFILES` and `--config`.
  The one deliberate exception, profile-name validation, is described in
  [Names](#names).
- **`ConfigManager` carries only its format set.** `ConfigManager<S = Enabled>` and
  `Reloader<S = Enabled>`: no plan or source type leaks into them, `Live<T>` or upwell's
  `Cfg<T>` and DI, and code that names neither sees `Enabled` (owner, on #38).
- **A third-party crate can add a format, a source and a plan without changing aquifer.**
- **One `FilePattern` resolves both profile files and include files.**
- **Layer order is precedence,** and it is written down once (see [Layers and
  precedence](#layers-and-precedence)).
- **A reload runs the plan again with the selection frozen at load.** It reads what a fresh load
  with that selection would read, which keeps the #17/#18 fixes.
- **The regression baseline (`tests/baseline/`) passes with no edited row.**

## Non-goals

- **`FromConfig` / `ConfigReader` (#5).** Plans read typed values with serde for now, through
  `Round::get`. That call moves to `FromConfig` when #5 lands.
- **Async sources, the fetch phase and `load_async` (#8).** This design only keeps the seam open
  (see [Compatibility with related issues](#compatibility-with-related-issues)).
- **Secrets and redaction (#9).** Origins, watch hints and errors never carry values, so #9 has
  nothing to undo here.
- **The front-door builder (#12) and an environment-variable source (`.env("APP_")`).**
  `ConfigManagerBuilder`, `Files` and `FilePattern` are the primitives #12 builds on. #12
  later added them on top: see [The environment layer (#12)](#the-environment-layer-12).
- **Writing config to files.** `Render` (below) writes a tree back to text. A dump API on the
  manager or reloader, and writing files, are not part of this design.
- **Triggers and the file watcher.** They belong to #7 (design #32), which defines
  `ReloadTarget::watch_hints()` and `WatchHint::File`. This design feeds those hints.
- **Any change to merge semantics, placeholder resolution, defaults seeding or the reloader's
  concurrency model.**

## Anti-goals

- **No convention in the core.** aquifer names no base name, no pattern, no profile variable and
  no directory. Every one of them comes from the caller, and `ProfilePlan` has no default pattern.
- **No globbing.** A `FilePattern` substitutes a name that someone listed. It never matches files
  on disk, so `dev-eu.toml` can never be pulled in by `dev`.
- **No global registry.** Formats are composed as a type-level list in the application's own
  code. There is no `inventory` or `linkme`, and no process-wide state.
- **No async in `Plan` or `Source`.** Plans stay synchronous, and the core stays
  runtime-agnostic.
- **No `upwell` name anywhere in aquifer.** That includes `UPWELL_PROFILES` and `application` in
  signatures, docs and errors.

## Constraints

From `AGENTS.md`, the issues and the owner's answers:

- **Features only add API.** A feature never changes an existing signature or behaviour.
- **No `upwell-*` dependency, ever.**
- **Formats are features of `aquifer`, not companion crates** (owner, Q2).
- **Profiles are a `profiles` feature, off by default** (owner, Q3).
- **The core stays synchronous and runtime-agnostic.**
- **No new dependency.** This design needs none: there is no glob crate and no graph crate.
- **Error messages never contain resolved values** (error-ownership design, rule 2). Include
  names may appear, since they name files (owner, Q4).
- **Breaking changes are allowed.** The crate is pre-release (`0.0.0`). Each breaking change is
  listed under [Migration](#migration) and goes into `CHANGELOG.md` in the PR that makes it.

## Approaches

Four choices shape everything else. For each one, the options and the pick follow. Prior art
closes the section.

### 1. Static or dynamic dispatch of plans and sources

- **A. A typestate builder that composes plans statically and erases them once (recommended).**
  - `ConfigManager::builder().plan(a).plan(b)` builds a `Chain<Chain<Nothing, A>, B>`.
  - `load()` boxes the whole chain once, into a `BoxedPlan` stored in the manager.
  - The public `Plan` trait can require `Clone`, so a stateful plan is a plain struct. The
    erasure goes through a crate-private, object-safe twin trait.
  - Lists assembled at runtime use `Plans` (a `Vec<BoxedPlan>`) and `Sources` (a
    `Vec<Arc<dyn Source>>`). `Sources` is the `Vec<Box<dyn Source>>` fallback that #3 asks for.
- **B. Dynamic throughout.** `Vec<Box<dyn Plan>>`, with no generic builder.
  - The types are simpler.
  - However, an object-safe `Plan` cannot require `Clone`. Every plan would then implement
    `clone_box` by hand, or keep its state behind `Arc<Mutex<_>>`.
- **C. Tuples.** `impl Plan for (A, B, …)`, up to some arity.
  - The arity is capped, and the documentation gets noisy.

Runtime cost does not decide between them: a load reads files. A is recommended for its
ergonomics. Its type is erased exactly once, at the manager boundary. Formats no longer follow
this rule: the owner's review of #38 keeps the format set static everywhere (see approach 3).

### 2. When a requested source is read

- **i. Immediately.** `round.layer(source)` reads and merges at once.
- **ii. Deferred (recommended).** A round only *requests* sources into a `Requests` sink.
  - The engine reads them after the round returns.
  - A *probe* is read and shown to the plan's next round without being merged.
  - A later round can **layer** a probe. That merges the value already read, with no second read.

ii keeps `Plan` synchronous while `load_async` (#8) fetches one round's sources concurrently.
Probe-then-layer is also what makes includes work: a file's include list must be known before
its dependencies can be ordered below it. Because each file is read once per run, there is no
window in which a file's include list and its merged content disagree.

### 3. How formats compose and how `F` goes away

> **Owner review of #38, 2026-11-30.** The owner rejected 3a's runtime conversion and chose a
> fully static set, kept as a type parameter everywhere (3d below). These decisions are binding:
>
> 1. **Fully static.** `AnyFormat`, `Formats` and the `Dynamic` alias are removed. Dispatch
>    recurses through the type list, as `fast-http-format`'s `DecodeSet` does:
>    `FormatSet::parse_by_extension(extension, text)` asks `H`, then `Tl`, and the first
>    claimant wins. The search order (`FormatSet::extensions()`) is a recursive walk that skips
>    an extension already claimed. There is no table of `fn` pointers and no runtime format
>    list; a `dyn Source` stays acceptable.
> 2. **The set is a type parameter everywhere, defaulted to `Enabled`:** `ConfigManager<S>`,
>    `Reloader<S>`, `StagedReload<S>`, the builder, and whatever the engine, plans, `Files`,
>    `File::by_extension` and the include graph need. This reverses "no format type in DI"
>    (#3), which the owner accepted.
> 3. **A single format is a set of one** (a blanket `impl<F: Format> FormatSet for F`), so
>    `ConfigManager<Toml>` works. With exactly one format feature on, `Enabled` is that format
>    itself (`Toml` with the default features), so `ConfigManager<Toml>` and `ConfigManager`
>    are the same type. Each alias step has three cfg arms, carrying the earlier steps'
>    features: its format ahead of the previous step, its format alone when it is the first
>    one on, or the previous step. The chain therefore ends in the last enabled format, not in
>    `Nil`. The formats PR made this change (the owner's follow-up on `source.rs:27`).
> 4. **More formats**, each an optional dependency behind its own feature, off by default:
>    `json` (`serde_json`), `json5`, `ron`, and `sonic-rs` as a separate `SonicJson` format that
>    also claims `.json` and precedes `Json` in `Enabled`. They land in the PR after #38.
>
> Consequences (my calls):
>
> - Duplicates are dropped per extension, not per format id: a later format still claims the
>   extensions no earlier format claimed. `Cons<Toml, Enabled>` with `toml` on still reads each
>   `.toml` file once.
> - The type-erased reload binding stages with the manager's `ResolverChain` instead of the
>   manager, so it stays object-safe and independent of `S`.
> - The set method is `parse_by_extension`, not `parse`, so `Toml::parse(text)` stays
>   unambiguous for a format that is also a set.
>
> **Owner review of the stack, 2026-12-01.** PRs #39 to #48 still converted the set into a
> runtime `Formats` value, and #42 dropped the manager's parameter again. The stack was
> reworked so that no PR head has `Formats`, `AnyFormat`, `Dynamic`, a table of parsers, a
> `dyn` format, a runtime list of formats or any conversion from a set to a value. Format
> selection always dispatches through `S: FormatSet`, and `S` defaults to `Enabled` in the
> public API. These rulings are binding:
>
> 1. **The manager keeps `ConfigManager<S = Enabled>`.** #42 is the move-only split of the
>    manager module; it no longer drops the parameter.
> 2. **Plans are generic over the set:** `trait Plan<S: FormatSet = Enabled>`, with
>    `Round<'run, S = Enabled>`. `Nothing`, `Single`, `Chain`, `Sources`, `Files`,
>    `ProfilePlan`, `BoxedPlan<S>` and `Plans<S>` are `Plan<S>`. The engine's
>    `run::<S, P: Plan<S>>` parses through `S`, with no erasure fallback, and `Round` has no
>    `formats()`.
> 3. **`Files` searches with `S::extensions()`.** `Files::formats::<T>()` returns `Files<T>`, and
>    `Files::format(F)` returns `Files<F>`. `File::new(path, Toml)` is a `File<Toml>` and keeps
>    its explicit format; `File::<S>::by_extension(path)` picks through the set.
> 4. **The builder** `ConfigManagerBuilder<P, S = Enabled>` produces `ConfigManager<S>`, and
>    `.formats::<T>()` changes `S` by type.
> 5. **Reload** takes `S` from the manager, never a formats value: `Reloader<S>` and
>    `StagedReload<S>` run the stored `BoxedPlan<S>` again with the same `S`.
> 6. **The migration and adapter tables** below match this API.
>
> Consequences (my calls):
>
> - `Files<N = Inherit>` narrows through a sealed `Narrowing` trait: `Inherit` searches with
>   the run's `S`, and a `FormatSet` `T` searches with `T` (`N::Set<S>`). `ProfilePlan<N>`
>   follows its root's narrowing, so profiles, the environment file and includes are searched
>   like the root. An exact root keeps its extension and its narrowing.
> - `Memory::new(Toml, text)` is a `Memory<Toml>`, and `Memory::tree(value)` a `Memory<Nil>`,
>   since a tree needs no parser.
> - `ConfigManager::<S>::from_str(text)` stays (it parses with the first format of `S`); the
>   earlier draft's `parse(format, text)` is not added.
> - `builder()` and `ConfigManager::load(plan)` exist on `ConfigManager<Enabled>` only; another
>   set starts with `builder().formats::<T>()`. The builder's `.plan(q)` takes any plan, and
>   `load()` requires the chain to be a `Plan<S>`.
> - `BoxedPlan<S>` erases only the plan. A `dyn Source` is acceptable: it is not a format.
> - Reload bindings stay independent of `S`: a binding stages with the resolver chain only.
> - The `profiles` feature joins the non-format features that `just features` runs alone.

- **a. A static format set, converted once (superseded by the owner's review of #38).**
  - `Format` is a trait on a stateless type, with associated consts and an associated `parse`.
  - Sets are type-level lists (`Cons<H, Tl>`, `Nil`, tuples), as in `fast-http-format`.
    `Enabled` lists every built-in format whose feature is on.
  - The builder carries the set as a type parameter (`ConfigManagerBuilder<P, S = Enabled>`).
    `load()` converts it, once, into a `Formats` value: an ordered list of `fn` pointers.
  - `ConfigManager`, `Reloader` and DI never see a format type. This mirrors approach 1.
- **b. Object-safe format values in a runtime `Formats` list.** This was the previous draft.
  - It would allow per-instance parser options.
  - It contradicts the owner's choice, and gives up compile-time composition through `Enabled`.
- **c. Keep `ConfigManager<F>`.** The parameter would leak into DI, which #3 forbids.
- **d. A static set kept as a type parameter everywhere (the owner's decision on #38).**
  - Lookups recurse through the set's types; nothing is converted to a runtime list.
  - `ConfigManager<S = Enabled>`, `Reloader<S = Enabled>` and the plan side carry `S`.

### 4. Where TOML and YAML live

Decided by the owner (Q2). Each built-in format is a feature-gated module of `aquifer`:
`format::toml` (feature `toml`, default on) and `format::yaml` (feature `yaml`). They are
re-exported at the root as `aquifer::Toml` and `aquifer::Yaml`.

- `from_toml` and `from_yaml` become crate-private, so no `toml` or `serde_yaml_ng` type is
  part of aquifer's public API.
- A later format such as `json` follows the same shape.

### 5. Prior art

| System | Adopted | Rejected |
| --- | --- | --- |
| Spring Boot (`application-{profile}`, `spring.profiles.active`, `spring.config.import`, profile groups) | Optional profile files. Selection from CLI, then environment, then a property (`Select::first`). The active-profile key is honoured only in the root (Spring forbids it in profile-specific files). Profile groups fall out of one shared pattern: profile `prod` including `proddb` loads exactly the file that profile `proddb` would. | Imports that override the importer (the owner chose "dependency below includer"). The `optional:` import prefix is deferred; a table form `{ name, optional = true }` can add it later without a break. |
| figment (`Provider`, `Metadata`, `Profile`, `merge`/`join`) | A provider that carries metadata for errors becomes `Source` plus `Origin`. `merge` versus `join` is expressed by plan order. | Profiles as sections inside one file (`[default]`, `[debug]`). A third-party plan can do this over `Round::previous`, so it stays out of the core. |
| `config` crate (`File::with_name`, `required(false)`, `FileFormat`, run-mode files) | Extension search over the enabled formats (`Files::new`). Required versus optional per source. The run-mode pattern (`default`, then `{run_mode}`) as an environment root, or a chained plan. | A closed `FileFormat` enum. Formats here are open types in a set. |
| Kustomize overlays (`resources: [../base]`, components) | An overlay includes its base and patches above it, which is "dependency below includer". Cycles are rejected. | References by relative path. Names go through the pattern, so nothing escapes the directory. |

## Design

### Formats (#2)

```rust
/// An open format identifier, such as `"toml"`. Third-party formats define their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FormatId(&'static str);

impl FormatId {
    pub const fn new(name: &'static str) -> Self;
    pub const fn as_str(self) -> &'static str;
}

impl fmt::Display for FormatId { /* the name */ }

/// A config text format, implemented by a stateless type (usually a unit struct).
pub trait Format: 'static {
    /// The format's identifier.
    const ID: FormatId;
    /// The file extensions this format claims by default, without the dot.
    const EXTENSIONS: &'static [&'static str];
    /// Parses source text into the normalized tree, parsing `${…}` in every string leaf.
    fn parse(text: &str) -> Result<ConfigValue, TemplateError>;
}

/// An ordered, statically known list of formats. Earlier entries win an extension both claim.
/// Every lookup recurses through the set's types.
pub trait FormatSet: 'static {
    /// Number of formats in the set.
    const LEN: usize;
    /// Whether a format of the set claims `extension`.
    fn claims(extension: &str) -> bool;
    /// Parses `text` with the first format that claims `extension`.
    fn parse_by_extension(extension: &str, text: &str) -> Option<Result<ConfigValue, TemplateError>>;
    /// Parses `text` with the set's first format (an in-memory document).
    fn parse_first(text: &str) -> Option<Result<ConfigValue, TemplateError>>;
    /// Appends the set's extensions in search order, skipping those already claimed.
    fn claim(claimed: &mut Vec<&'static str>);
    /// Every extension the set claims, each once, in search order.
    fn extensions() -> Vec<&'static str>;
}

/// The empty set, terminating a `Cons` list.
#[derive(Clone, Copy, Debug)]
pub struct Nil;

/// Format `H` followed by the set `Tl`, e.g. `Cons<Json5, Enabled>`.
pub struct Cons<H, Tl>(PhantomData<fn() -> (H, Tl)>);

impl FormatSet for Nil { /* LEN = 0 */ }
impl<H: Format, Tl: FormatSet> FormatSet for Cons<H, Tl> { /* LEN = 1 + Tl::LEN; H, then Tl */ }
impl<F: Format> FormatSet for F { /* a set of one: Cons<F, Nil> */ }
// tuple sets `(A,)` through `(A, B, C, D, E, F)`, as in fast-http-format

#[cfg(feature = "toml")] pub struct Toml;   // module format::toml; ID "toml", EXTENSIONS ["toml"]
#[cfg(feature = "yaml")] pub struct Yaml;   // module format::yaml; ID "yaml", EXTENSIONS ["yaml", "yml"]

// in format/set.rs
type Set0 = Nil;
impl_set!(Set1 = ("yaml", format::yaml::Yaml); prev = Set0);
impl_set!(Set2 = ("toml", format::toml::Toml); prev = Set1);
/// Every built-in format whose feature is enabled: toml, then yaml (the old `Dynamic` order).
pub type Enabled = Set2;

pub struct ConfigManager<S = Enabled> { /* … */ }
pub struct Reloader<S = Enabled> { /* … */ }

/// Write support, a separate trait so formats without a renderer have no method that only
/// fails. Every built-in format implements it.
pub trait Render: Format {
    fn render(value: &ConfigValue) -> Result<String, RenderError>;
}

/// A set whose formats all render; the first claimant of an extension renders it, as it
/// parses it. Implemented for `Nil`, `Cons<H: Render, Tl: RenderSet>`, the tuples and every
/// `F: Render`, so `Enabled` is one under every combination of features.
pub trait RenderSet: FormatSet {
    fn render_by_extension(extension: &str, value: &ConfigValue)
        -> Option<Result<String, RenderError>>;
}

/// The format, the dotted path to the node it cannot write and why; never a value.
pub struct RenderError { format: FormatId, path: String, kind: RenderErrorKind }

#[non_exhaustive]
pub enum RenderErrorKind {
    Null, IntOutOfRange { range: &'static str }, NonFiniteFloat, RootNotTable, DuplicateKey,
    Unsupported(&'static str),
}
```

- **Order and duplicates (my call).** The head of a set comes first, and an earlier entry wins an
  extension that a later entry also claims.
  - `Cons<MyToml, Enabled>` therefore replaces the built-in TOML parser for `.toml` files.
  - This takes the place of the previous draft's `Formats::with`.
  - It matches fast-http, where earlier entries win `Accept` ties.
- **Search order.** A `Files` search tries `<base>.<ext>` for each extension in `extensions()`
  order. Every candidate that exists is merged, in that order, as `Dynamic` does today.
- **Stateless formats, and the source that carries its own parser.** This is the conflict the
  owner flagged, settled as my call:
  - A source names its format explicitly (`File::new(path, Toml)`), and that format need not be
    in any set.
  - The set only supplies extension defaults and the search order. So a static set and a
    per-source parser do not fight: the source's choice wins, and the set is never consulted.
  - What the static model rules out is a parser with *runtime* options. Such a parser becomes a
    newtype format with fixed options (`struct StrictToml`), or a custom `Source` that builds its
    `ConfigValue` itself.
- **Format values.** A source that names one format takes it as a value
  (`File::new(path, Toml)`, `Memory::new(Toml, text)`, `Files::exact(p).format(Toml)`). The
  value only names the type, which keeps call sites short; it works because formats are unit
  structs. Everything else takes the set as a type (`ConfigManager::<Toml>::from_str(text)`,
  `.formats::<T>()`).
- **`parse` takes `&str` (my call).** Every realistic config format is text. A binary format can
  be a custom `Source`.
- **Building trees.** Third-party formats build trees from the public `ConfigValue` variants and
  `ConfigValue::parsed_str`. Both exist today.
- **Rendering writes the raw tree.** A string leaf is written as its source text
  (`ConfigStr::to_source`): each placeholder as `${key}` or `${key:default}`, never resolved,
  and a literal `$` doubled only where it would otherwise start a placeholder. So
  `F::parse(&F::render(&tree)?)? == tree` for every tree `F` can represent (TOML reads a
  table's keys back sorted). A node `F` cannot represent is a `RenderError`, never a silent
  change: `null` in TOML, integers past `i64` (TOML) or `u64` (the others), infinite or NaN
  floats in JSON, a TOML root that is not a table, a repeated key, and a JSON5 float with no
  fraction, which the `json5` writer prints as an integer. The built-in formats check a tree
  against their limits first, then write it with their crate's serde serializer; a serializer
  error that slips past the checks is reported at the root without its message, since that
  message may quote a value.
- **"Features only add API" holds:**
  - `Enabled` is a type alias that grows when a format feature turns on. Code that names
    `Enabled`, or is generic over `S: FormatSet`, compiles unchanged.
  - `Cons<MyFormat, Enabled>` compiles under every combination of features. With none, `Enabled`
    is `Nil`, and the set is `Cons<MyFormat, Nil>`. Even `Cons<Toml, Enabled>` with `toml` on
    compiles: the search skips an extension already claimed, so the type system need not reject
    the duplicate.
  - An integration test (`tests/format_set.rs`) defines `type Mine = Cons<TestFormat, Enabled>`
    and loads through it. It runs with no features, the default features and all features.
  - The one thing that grows with a feature is what a search through `Enabled` finds. With `yaml`
    on, it also finds `.yaml` files, which is the feature's purpose and today's `Dynamic`
    behaviour. Code that wants a fixed search names its set, such as `(Toml,)`.

### Sources and origins (#3)

```rust
/// Where a layer came from. Used in errors, logs, `sources()` and reload reports; never holds
/// a value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Origin {
    /// A file.
    File(PathBuf),
    /// An in-memory document; the label defaults to `<in-memory>`.
    Memory(Cow<'static, str>),
    /// The environment variables with `prefix`, shown as `env:<prefix>*`. (Added by #12.)
    Env { prefix: Cow<'static, str> },
    /// Anything else. `kind` names the source type (`"consul"`); `name` identifies the item
    /// and must not embed credentials.
    Custom { kind: &'static str, name: String },
}

impl Origin {
    pub fn path(&self) -> Option<&Path>;
}

impl fmt::Display for Origin { /* the path, `<label>`, or `kind:name` */ }

/// Whether an absent source fails the load or is skipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Required,
    Optional,
}

/// What a watcher should observe so that a change to this source triggers a reload. A hint
/// may name something that does not exist yet.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WatchHint {
    /// A file; a watcher observes its directory, since editors replace files. (From #7.)
    File(PathBuf),
    /// A directory whose listing matters; a watcher observes it, or its nearest existing
    /// ancestor while it is absent. (Added here, in PR 6.)
    Dir(PathBuf),
}

/// One readable piece of configuration that carries its own parser.
pub trait Source: Send + Sync + 'static {
    /// Where it comes from.
    fn origin(&self) -> &Origin;

    /// Reads and parses it. `Ok(None)` means the item is absent (a file that does not exist);
    /// the engine then applies `presence`. Any other failure is an error.
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError>;

    /// Whether absence fails the load. Defaults to `Required`.
    fn presence(&self) -> Presence {
        Presence::Required
    }

    /// What to watch for changes. Defaults to nothing.
    fn watch(&self) -> Option<WatchHint> {
        None
    }
}

/// A file parsed by a format of the set `S`, picked statically.
pub struct File<S = Enabled> { /* origin, presence, pick: Extension | First, PhantomData<S> */ }

impl<F: Format> File<F> {
    /// A required file parsed with `format`, whatever its extension; it need not be in any set.
    pub fn new(path: impl Into<PathBuf>, format: F) -> Self;
}

impl<S: FormatSet> File<S> {
    /// A required file whose format `S` picks by extension; fails with
    /// `ConfigError::UnsupportedFormat` when there is no extension or no format of `S` claims it.
    pub fn by_extension(path: impl Into<PathBuf>) -> Result<Self, ConfigError>;
    /// This file, skipped when absent.
    pub fn optional(self) -> Self;
}

/// An in-memory document, parsed at each read (so a reload keeps it).
pub struct Memory<S = Enabled> { /* label, text or tree, PhantomData<S> */ }

impl<F: Format> Memory<F> {
    pub fn new(format: F, text: impl Into<Arc<str>>) -> Self;
}

impl Memory<Nil> {
    /// An already built tree, for embedded defaults and tests; no parser.
    pub fn tree(value: ConfigValue) -> Self;
}

impl<S: FormatSet> Memory<S> {
    pub fn labelled(self, label: impl Into<Cow<'static, str>>) -> Self;
}

// `Clone` and `Debug` are implemented by hand, without bounds on `S`.
```

- **The engine owns the required-or-optional policy.** The source only reports which one it is.
  - This applies the policy the same way at load and at reload, which is the rationale of #18.
  - `File::read` reads directly, and `NotFound` becomes `Ok(None)`. There is no exists-check
    first, as with `Discovery` today, so a file that disappears between a check and the read is
    skipped too.
- **An absent required source** fails with `ConfigError::MissingSource { origin }`.
- **`File::watch` returns `WatchHint::File(path)` even when the file is absent.** A watcher
  therefore sees an optional profile file that is created later.
- **`WatchHint::File` comes from #7. PR 6 adds `WatchHint::Dir`.**
  - `Dir` is for plans that list a directory, such as a third-party `conf.d`-style plan, through
    `Requests::watch`.
  - Built-in plans emit only `File` hints: includes are listed by name, never by directory
    listing.
  - The enum is `#[non_exhaustive]`, so adding `Dir` is additive for #7's watcher. The watcher
    gains a `Dir` arm as #32 describes.
- **`origin` returns `&Origin` (my call).** It borrows, and every source stores its origin
  anyway.

### The environment layer (#12)

Added after this design, by #12. The built-in sources are `File`, `Memory` and `Env`.

```rust
/// The environment variables whose names start with a prefix, as one layer.
#[derive(Clone)]
pub struct Env { /* origin: Origin::Env { prefix }, separator, vars: Process | Given */ }

impl Env {
    /// Reads the process environment at each run, so every reload reads it again.
    pub fn prefixed(prefix: impl Into<Cow<'static, str>>) -> Self;
    /// Reads a given list instead, for tests and embedding; a later duplicate wins.
    pub fn from_vars<K: Into<OsString>, V: Into<OsString>>(
        prefix: impl Into<Cow<'static, str>>,
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> Self;
    /// Nests on `separator` instead of `__`; an empty one nests nothing.
    pub fn separator(self, separator: impl Into<Cow<'static, str>>) -> Self;
}

#[non_exhaustive]
pub enum EnvError {
    EmptySegment { name: String },
    Conflict { scalar: String, nested: String },
}

impl<P, S: FormatSet> ConfigManagerBuilder<P, S> {
    /// `.plan(Files::exact(path))`: one required file, format by extension through `S`.
    pub fn file(self, path: impl Into<PathBuf>) -> ConfigManagerBuilder<Chain<P, Files>, S>;
    /// `.source(Env::prefixed(prefix))`.
    pub fn env(self, prefix: impl Into<Cow<'static, str>>)
        -> ConfigManagerBuilder<Chain<P, Single<Env>>, S>;
}
```

- **Names (owner's choice).** The prefix is matched case-sensitively and stripped; the rest is
  split on the separator, then each segment is lowercased, so a single `_` stays inside a key:
  `APP_SERVER__PORT` → `server.port`, `APP_LOG_LEVEL` → `log_level`,
  `APP_DB__POOL__MAX_SIZE` → `db.pool.max_size`. Variables without the prefix are ignored.
- **Values (owner's choice).** Each value is a literal `ConfigStr` (`ConfigStr::literal`), never
  parsed for `${...}`. Binding coerces strings, so `"8080"` binds into a `u16`. There are no
  arrays and no index syntax; arrays come from files.
- **Case collisions.** Variables are taken in order of their original names, by byte, and a
  later one wins: `APP_port` wins over `APP_PORT` whatever order the environment lists them in.
- **Bad input.** A name or value that is not UTF-8 is skipped with a `debug!` naming the
  variable. An empty segment (`APP___X`, `APP_X__`, the bare prefix) and a value where another
  variable nests a key (`APP_SERVER` with `APP_SERVER__PORT`) fail with
  `ConfigError::Source { origin, source: EnvError }`. Errors and logs name variables, never
  values.
- **Origin.** `Origin::Env { prefix }`, a dedicated variant: `Origin` is `#[non_exhaustive]`
  and matched only inside its own module, so the variant is additive. The layer has no watch
  hints.

### Plans and rounds (#3)

```rust
/// Whether a plan runs for the initial load or for a reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Load,
    Reload,
}

/// Whether a plan wants another round after the sources it just requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Done,
}

/// Decides which sources to read, in rounds.
///
/// Each run starts from a clone of the plan. At round 0 a plan resets its per-run progress;
/// whatever it keeps across round 0 is what it freezes for reloads (see "Reload").
/// A plan is a `Plan<S>` for the sets it can run under; most built-in plans are for every `S`.
pub trait Plan<S: FormatSet = Enabled>: Clone + Send + Sync + 'static {
    /// Requests this round's sources into `requests` and says whether to continue.
    fn round(&mut self, round: &Round<'_, S>, requests: &mut Requests)
        -> Result<Flow, ConfigError>;
}

/// What a plan sees in one round of a run under the set `S`.
pub struct Round<'run, S = Enabled> { /* private; PhantomData<fn() -> S> */ }

impl<S: FormatSet> Round<'_, S> {
    /// This plan's round number, from 0 (local to the plan inside a chain).
    pub fn index(&self) -> usize;
    /// Load or reload.
    pub fn phase(&self) -> Phase;
    /// Everything merged so far, by every plan, placeholders unresolved.
    pub fn merged(&self) -> &ConfigValue;
    /// The sources this plan requested in its previous round, in request order, as read.
    pub fn previous(&self) -> &[Read];
    /// Looks `key` up in the manager's resolver chain. A resolver failure is
    /// `ConfigError::Provider { key }` (fail closed), as `UPWELL_PROFILES` is today.
    pub fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ConfigError>;
    /// Deserializes `path` of `tree`, resolving placeholders against `tree` and the chain.
    /// `Ok(None)` when the path is absent.
    pub fn get<T: DeserializeOwned>(&self, tree: &ConfigValue, path: &str)
        -> Result<Option<T>, ConfigError>;
}

/// One source as the engine read it.
pub struct Read { /* origin, value: Option<ConfigValue>, probe: Option<Probe> */ }

impl Read {
    pub fn origin(&self) -> &Origin;
    /// The source's own tree; `None` when it was optional and absent.
    pub fn value(&self) -> Option<&ConfigValue>;
    /// The probe handle, when this read was a probe.
    pub fn probe(&self) -> Option<Probe>;
}

/// A source read by a probe in this run, which a later round may layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Probe { /* run id, index */ }

/// The sink a round requests sources into.
pub struct Requests { /* … */ }

impl Requests {
    /// Reads `source` after the round and merges it above everything before it.
    pub fn push(&mut self, source: impl Source);
    /// Reads `source` after the round and shows it to the next round, without merging it.
    pub fn probe(&mut self, source: impl Source) -> Probe;
    /// Merges the value `probe` read, without reading it again. A probe may be layered more
    /// than once; each time is one layer.
    pub fn layer(&mut self, probe: Probe);
    /// `layer`, with the top-level `key` removed from the merged copy.
    pub fn layer_without(&mut self, probe: Probe, key: &str);
    /// Watches something the plan itself looked at.
    pub fn watch(&mut self, hint: WatchHint);
}
```

The engine, which is crate-private, runs a plan as follows:

1. It starts with an empty table and clones the stored plan. The run is `run::<S, P>`: every
   source the plan requests parses through its own set, and a `Files` request searches
   `S::extensions()`; nothing converts `S` into a value.
2. For each round up to `MAX_ROUNDS`, it calls `round`, then handles every request in order:
   - It reads a pushed or probed source. Each request's watch hint is recorded, present or not.
   - An absent optional source is skipped and logged with `trace`.
   - An absent required source is `MissingSource`.
   - A present pushed source, or a layered probe, is merged with the existing `merge_into` and
     recorded as a source.
   - A probe is kept for the rest of the run.
3. When a round returns `Done`, the requests of that round are still handled, then the run ends.
4. A plan still at `Continue` after `MAX_ROUNDS` fails with `ConfigError::RoundLimit { limit }`.
   Layering a probe from another run fails with `ConfigError::UnknownProbe`.

The run returns:

- the tree;
- the origins of the merged layers, in merge order;
- the deduplicated watch hints;
- the plan's final state.

Notes:

- **`MAX_ROUNDS = 64` (my call).** It is a constant, like `MAX_RESOLUTION_DEPTH`.
  - `ProfilePlan` uses at most 3 + the include depth rounds: 11 at the default depth of 8, 35
    at the maximum of 32.
  - The cap exists so that a buggy third-party plan fails instead of spinning.
- **Cycle detection lives where a plan can loop on data: the include graph** (see
  [Includes](#includes-a-dependency-graph)). The engine's own guarantee is termination through
  `MAX_ROUNDS`. A general "same origin requested twice" check would be wrong. The baseline pins
  that a repeated profile (`dev, eu, dev`) merges `application-dev` again at its later position.
- **`Round::get`** uses serde today. Its bound becomes `FromConfig` with #5.

Composition and fallbacks:

```rust
/// No rounds. The start of every builder chain, and what `ConfigManager::empty` runs.
#[derive(Clone, Copy, Default)]
pub struct Nothing;                                  // Plan<S> for every S

/// Runs `A` to completion, then `B`. `B` sees everything `A` merged; its `previous` starts empty.
#[derive(Clone)]
pub struct Chain<A, B> { /* … */ }                   // Plan<S> when A and B are

/// One source as a one-round plan.
#[derive(Clone)]
pub struct Single<T>(pub T);                         // Plan<S> for every S

/// Sources chosen at runtime, all requested in one round (the `Vec<Box<dyn Source>>` fallback).
#[derive(Clone, Default)]
pub struct Sources(pub Vec<Arc<dyn Source>>);        // Plan<S> for every S

/// A type-erased plan for the set `S`. What `ConfigManager<S>` stores; also lets runtime code
/// build lists.
pub struct BoxedPlan<S = Enabled> { /* Box<dyn ErasedPlan<S>> */ }

impl<S: FormatSet> BoxedPlan<S> {
    pub fn new(plan: impl Plan<S>) -> Self;
}

/// Plans chosen at runtime, run in order.
pub struct Plans<S = Enabled>(pub Vec<BoxedPlan<S>>);

// `BoxedPlan<S>` and `Plans<S>` are `Plan<S>`.
```

`ErasedPlan<S>` is crate-private, with `round` and `clone_box` and a blanket impl for every
`P: Plan<S>`. It is the only `dyn` at the plan level, and it erases the plan only: the set
stays a type, so a stored plan reruns through the same `S`.

### Layers and precedence

A **layer** is one source that was read and merged. The order of layers is the precedence order.
A later layer deep-merges over every earlier one: tables merge key by key, and a scalar or array
replaces whatever is below it. This is the existing `merge_into`, and its behaviour does not
change. Layers are ordered as follows:

1. Chained plans run in builder order (`.plan(a).plan(b)`: `b` wins).
2. Within a plan, rounds run in order.
3. Within a round, sources and layered probes are merged in request order.
4. A probe is a layer only when layered.

Two more inputs sit outside the plan, as they do today:

- A staged `ConfigOverlay` merges above every layer.
- Bound defaults (`with_config`) fill only the leaves still missing, below every layer.

`ProfilePlan` adds its own order (owner's rule):

- First the root group, then one group per profile, in profile order.
- Each group is that file's whole include closure, with its dependencies below the file.
- A file included again by a later profile merges again in that profile's group. So each
  profile, with everything it includes, overrides everything before it.

See [Includes](#includes-a-dependency-graph). This list goes into the `ConfigManager` docs and
the README in PR 5.

### The manager boundary

```rust
/// The merged configuration tree, over the format set `S`. Only the plan is erased at `load`.
pub struct ConfigManager<S = Enabled> {
    root: ConfigValue,
    resolvers: ResolverChain,
    plan: BoxedPlan<S>,         // the load run's final state: what a reload runs again, with `S`
    sources: Vec<Origin>,       // merged layers, in merge order
    watch: Vec<WatchHint>,
    bindings: Vec<ConfigBinding>,
}

impl ConfigManager {            // `Enabled` only
    pub fn builder() -> ConfigManagerBuilder<Nothing>;
    /// `builder().plan(plan).load()`: the `Enabled` set, the default (environment) resolvers.
    pub fn load(plan: impl Plan) -> Result<Self, ConfigError>;
}

impl<S: FormatSet> ConfigManager<S> {
    /// One in-memory document, parsed with the first format of `S`; `UnsupportedFormat` when
    /// `S` is empty. `ConfigManager::<Toml>::from_str(text)` as before.
    pub fn from_str(text: &str) -> Result<Self, ConfigError>;
    /// No layers; environment placeholder resolution only.
    pub fn empty() -> Self;
}

impl<S> ConfigManager<S> {
    pub fn sources(&self) -> &[Origin];
    pub fn watch_hints(&self) -> &[WatchHint];
    // get, get_config, get_declared, resolve_raw, contains, with_resolvers, with_resolver,
    // with_config, with_declared, register_binding, bindings, with_directories (dirs):
    // unchanged, generic over `S`. The trigger settings leave with #7 (#32).
}

/// Builds a manager from plans composed in precedence order, over a static format set.
pub struct ConfigManagerBuilder<P, S = Enabled> { /* plan: P, resolvers, PhantomData<fn() -> S> */ }

impl<P, S: FormatSet> ConfigManagerBuilder<P, S> {
    pub fn plan<Q>(self, plan: Q) -> ConfigManagerBuilder<Chain<P, Q>, S>;
    pub fn source<T: Source + Clone>(self, source: T) -> ConfigManagerBuilder<Chain<P, Single<T>>, S>;
    /// The set plans search and parse with, by type, e.g. `.formats::<Cons<Json5, Enabled>>()`.
    pub fn formats<T: FormatSet>(self) -> ConfigManagerBuilder<P, T>;
    /// The chain used while loading (profile variables) and afterwards (placeholders).
    pub fn resolvers(self, resolvers: ResolverChain) -> Self;
    pub fn resolver(self, resolver: Box<dyn Resolver>) -> Self;
    #[cfg(feature = "dirs")]
    pub fn directories<L: Layout>(self, directories: &Directories<L>) -> Self;
}

impl<P: Plan<S>, S: FormatSet> ConfigManagerBuilder<P, S> {
    /// Runs the plan (phase `Load`) under `S` and erases it into the manager.
    pub fn load(self) -> Result<ConfigManager<S>, ConfigError>;
}
```

- **`from_str` stays (owner's rework).** It already names the set by type, so no
  `parse(format, text)` is added.
- **Removed:** `Dynamic`, `into_dynamic`, `format()` and the old `Format::{ID, parsers}`.
  `Reloader::new` takes a `ConfigManager<S>`.
- **The format set is chosen once per manager (my call),** on the builder, so every plan
  searches the same extensions. A single `Files` can still narrow it (`Files::formats::<T>()`,
  which returns a `Files<T>`).

### Loading primitives: `Files` and `FilePattern` (#4, owner Q1)

```rust
/// Config files under a directory by base name, or one exact file. A one-round plan.
/// `N` is the set it searches: `Inherit` (the run's `S`) or a `FormatSet`.
pub struct Files<N = Inherit> { /* Search { dir, base } | Exact { path }, pick, PhantomData<N> */ }

/// Which set a `Files` searches with; sealed. `N::Set<S>` is `S` for `Inherit` and `T` for a
/// set `T`.
pub trait Narrowing: Sealed + 'static { type Set<S: FormatSet>: FormatSet; }
pub struct Inherit;

impl Files {
    /// Every `<dir>/<base>.<ext>` for each extension of the run's set, in search order, each
    /// optional.
    pub fn new(dir: impl Into<PathBuf>, base: impl Into<Cow<'static, str>>) -> Self;
    /// Every candidate of `pattern`'s file for `name`, beside `<dir>/<base>`, each optional.
    pub fn named(dir: impl Into<PathBuf>, base: impl Into<Cow<'static, str>>,
                 pattern: &FilePattern, name: &str) -> Result<Self, InvalidName>;
    /// Exactly `path`, required, with its format picked by extension.
    pub fn exact(path: impl Into<PathBuf>) -> Self;
}

impl<N: Narrowing> Files<N> {
    /// Searches with the set `T` instead of the run's.
    pub fn formats<T: FormatSet>(self) -> Files<T>;
    /// Parses with `format` alone: an exact file whatever its extension, a search only its
    /// extensions.
    pub fn format<F: Format>(self, format: F) -> Files<F>;
    /// The directory and base name a pattern resolves against. For `exact`, the file's parent
    /// and stem.
    pub fn base(&self) -> (&Path, &str);
}

impl<S: FormatSet, N: Narrowing> Plan<S> for Files<N> { /* requests `File<N::Set<S>>`s */ }

/// How a name becomes a file next to a base: a template over `{base}` and `{name}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePattern { /* parsed segments */ }

impl FilePattern {
    /// Parses `template`.
    pub fn new(template: &str) -> Result<Self, PatternError>;
    /// The file stem for `name`, relative to the base's directory and without an extension.
    pub fn stem(&self, base: &str, name: &str) -> Result<PathBuf, InvalidName>;
}
```

**The pattern (my call on its shape):**

- **Placeholders.** `{name}` must appear exactly once. `{base}` may appear any number of times.
  `{{` and `}}` are literal braces. Any other placeholder is an error.
  - `"{base}-{name}"` gives `application-dev` (today's upwell profiles).
  - `"{base}.{name}"` gives `dev.redis` (the owner's include example).
  - `"{base}/{name}"` gives `dev/redis`, a subdirectory of explicitly listed files.
- **Path rules.** `/` separates directories. An absolute template, `.` or `..` segments, an empty
  segment and a trailing `.` are rejected at construction with `PatternError`.
  - Names are validated separately (see [Names](#names)), so no name can escape the directory.
  - `PatternError` is its own error type, since a pattern is built before any load.
- **Extensions come from the formats, never from the pattern.** There is no `{ext}`
  placeholder.
  - The candidates for a stem are `<dir>/<stem>.<ext>` for each extension the formats claim, in
    search order. Every candidate that exists is read, in that order.
  - This keeps "the extension picks the parser" true everywhere. It also means turning on `yaml`
    makes every pattern find `.yaml` too, with no change to the pattern.
  - **An exact root narrows the candidates to its own extension and format.** With
    `Files::exact("conf/app.toml")`, profile `dev` resolves only to `conf/app-dev.toml`, parsed
    with the root's format (also when `.format(f)` overrides it). This is exactly today's
    `load_file`, which reads `<stem>-<profile>.<ext>` with the base file's parser.
- **No default pattern.** A default would be a convention in the core. Upwell's adapter passes
  `"{base}-{name}"`.

**Primitives and the old loaders.**

| Old loader | Equivalent primitive |
| --- | --- |
| `ConfigManager::<Dynamic>` directory search | `Files::new(dir, "application")` with `Enabled` |
| `ConfigManager::<Toml>` | `builder().formats::<Toml>()`, or `Files::new(dir, base).formats::<Toml>()` for one search |
| `load_file`'s base | `Files::exact` |

- `Files::exact` with an unknown extension, or none, fails with `UnsupportedFormat { path }`,
  and the baseline pins both cases. The extension is only a default: `.format(f)` overrides it,
  as #2 asks.
- `Files::named` is the primitive for "one named file beside a base" without profiles, for
  example when an application picks a name itself.

**#12's front door builds on these primitives.** `Config::builder()` would map its methods as
follows:

- `.file("app.toml")` is `.plan(Files::exact(p))`;
- `.dir("config", "app")` is `.plan(Files::new(…))`;
- `.profiles(pattern, select)` (feature `profiles`) is `.plan(ProfilePlan::new(…))`.

Nothing here has to change for #12.

### ProfilePlan (#4, feature `profiles`)

`ProfilePlan` has three concepts (owner, Q4):

- **The root file**, given as a `Files`, such as `dev.toml` or `application.toml`. It is always
  loaded, and nothing may include it. An optional **environment** selector chooses the root's
  base name at load (`APP_ENV=dev` makes the root `dev.toml`), which is #4's "exactly one active
  environment".
- **Profiles**: names enabled from outside (a CLI flag, an environment variable, the
  application's settings). They are ordered, and each one overrides everything before it.
- **Includes**: names a file declares as its dependencies. A dependency merges below the file
  that includes it.

One `FilePattern` resolves both profile names and include names against the root's directory
and base name. In a `dev` root with `"{base}.{name}"`:

- profile `eu` is `dev.eu.toml`;
- include `redis` is `dev.redis.toml`.

```rust
/// Where a selection comes from.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Selector {
    /// Names given by the caller (a CLI flag).
    Given(Vec<String>),
    /// A key looked up through the manager's resolver chain (the environment by default),
    /// comma-separated, trimmed, empty entries dropped.
    Env(Cow<'static, str>),
    /// A property path read from the root file only: a string (comma-separated) or an array
    /// of strings, placeholders resolved against the root file and the resolver chain.
    BaseKey(Cow<'static, str>),
}

/// How selectors combine. Selectors are listed highest priority first.
#[derive(Clone, Debug)]
pub struct Select { /* selectors, mode */ }

impl Select {
    /// The first selector that yields a non-empty list wins (#4: CLI, then env, then base key).
    pub fn first(selectors: impl IntoIterator<Item = Selector>) -> Self;
    /// Every selector contributes; lower-priority names come first, so a higher-priority
    /// selector wins a clash (today's `load_in`: `UPWELL_PROFILES`, then explicit).
    pub fn all(selectors: impl IntoIterator<Item = Selector>) -> Self;
    /// `first([Selector::Given(names)])`.
    pub fn given(names: impl IntoIterator<Item = impl Into<String>>) -> Self;
}

/// `N` is the root's narrowing: profiles, the environment file and includes are searched
/// like the root.
pub struct ProfilePlan<N = Inherit> { /* root: Files<N>, pattern, profiles, include key and depth, reselect, frozen selection */ }

impl<N: Narrowing> ProfilePlan<N> {
    /// The root alone; `pattern` maps profile and include names to files beside it. With
    /// nothing else configured it behaves exactly like `root`.
    pub fn new(root: Files<N>, pattern: FilePattern) -> Self;
    /// Chooses the root's base name: the first selector that yields a name wins, and it must
    /// yield exactly one. Without a selection, the root's own base is used.
    pub fn environment(self, selectors: impl IntoIterator<Item = Selector>) -> Self;
    /// The profiles, in override order (later wins).
    pub fn profiles(self, select: Select) -> Self;
    /// Honour `key` in every loaded file: a name or an array of names, each a dependency.
    pub fn includes(self, key: impl Into<Cow<'static, str>>) -> Self;
    /// How many levels of includes may sit below the root or a profile (default 8, at most
    /// 32: a larger value is clamped).
    pub fn include_depth(self, depth: usize) -> Self;
    /// Select again at every reload instead of keeping the load's selection.
    pub fn reselect_on_reload(self) -> Self;
}

impl<S: FormatSet, N: Narrowing> Plan<S> for ProfilePlan<N> { /* … */ }
```

The previous draft's `Naming` is replaced by `FilePattern`.

**Environments (my call).** #4 asks for an environment that selects `dev.toml` "plus its extras".
In the owner's model, that environment is simply the root, and its extras are the root's
includes.

- `environment([Given(cli), Env("APP_ENV")])` replaces the root's base name with the selected
  name, in the root's directory, searched like the root (its `N`).
- A selected environment must have a file. When no candidate exists, the load fails with
  `InvalidSelection { key, reason: NoFile }`, since a misspelt `APP_ENV=prdo` must not silently
  load nothing. With no selection, the root behaves exactly like its `Files`.
- `BaseKey` cannot select the environment, since nothing is loaded yet. It is rejected with
  `InvalidSelection { key, reason: BaseKeyForEnvironment }`.
- More than one name is `InvalidSelection { key, reason: MultipleEnvironments }`.
- The selection is frozen with the profiles.
- **Extras are includes, not a directory listing.** `dev.toml` lists `include = ["db",
  "cache"]`, and a pattern such as `"{base}/{name}"` maps them into a `dev/` directory. That
  keeps the order explicit and drops the previous draft's `read_dir`.
- **A base shared by every environment** is either an include with a pattern that ignores the
  base (`"{name}"` maps `common` to `common.toml`), or a chained plan:
  `.plan(Files::new(dir, "application")).plan(ProfilePlan::new(Files::new(dir, "application"),
  pattern).environment(…))`.

**Rounds.** Every file is read exactly once per run.

1. **Round 0** selects the environment (or reuses the frozen one) and handles the root's
   candidates.
   - With no profiles and no includes configured, it *pushes* them and returns `Done`. That costs
     exactly what `Files` alone costs.
   - Otherwise it *probes* them.
2. **Round 1** selects, during a load or when `reselect_on_reload` is set. Otherwise it reuses the
   frozen selection.
   - It probes every candidate of each distinct profile name. Profile files are optional, as
     they are today.
   - It probes the root's includes. Include files are required.
3. **Rounds 2 and up** probe the includes that the previous round's probes listed and that are
   not yet probed. Each round goes one level deeper (breadth-first discovery).
4. **The final round** builds the graph, rejects cycles, orders the layers (see below), and
   layers every probe in that order with `layer_without(probe, include_key)`. It returns `Done`.

**Selection rules:**

- The precedence that #4 asks for is `Select::first([Given(cli), Env(var), BaseKey(key)])`.
  `Select::all` exists for today's additive `load_in` semantics.
- `BaseKey` reads **only the root file's own tree**, not its includes and not the profiles. The
  key stays in the tree (my call), since it is ordinary data the application may read.
- A resolver failure on an `Env` selector is `ConfigError::Provider { key }`, exactly as today.
- A profile whose file is the root (possible with a pattern such as `"{name}"`) is rejected with
  `InvalidSelection { key, reason: RootFile { position } }`. Re-merging the root as a profile
  would contradict "the root is always loaded first".

#### Names

Profile and include names must match `[A-Za-z0-9_-][A-Za-z0-9_.-]*`. `FilePattern::stem`
enforces this, so it holds for every caller.

- An invalid profile name fails with `InvalidSelection { key, reason: InvalidName { position }
  }`. The message names the selector key and the position, never the name (my call), as profile
  names come from the environment.
- An invalid include name fails with `Include { origin, reason: InvalidName { position } }`.
- Today a profile name such as `../x` builds the path `application-../x.toml`. Rejecting it is
  the one intended difference from today's behaviour that the upwell adapter inherits. It affects
  only a name that contains a path separator, starts with `.`, or is empty.

#### Includes: a dependency graph

Includes are designed as a directed graph in which a cycle is an error (owner, Q4).

**Nodes and edges:**

- A node is a file stem: the root, each enabled profile, and each included name.
  - Node identity is the resolved stem path, so a name reached from several files is one node.
  - An include that resolves to the root's stem *is* the root, and therefore a cycle.
- A node may have several candidates, such as `dev.redis.toml` and `dev.redis.yaml`. They are
  layered together, in search order. The node's include list is theirs concatenated in that
  order (my call).
- Every loaded file is an includer: the root, the profiles, and the included files.
- An edge runs from a file to each name in its `include` key, in declaration order. The key holds
  a string or an array of strings, and placeholders resolve against that file and the resolver
  chain.
- Includes are required (my call). A name whose stem has no existing candidate fails with
  `Include { origin, reason: Missing { name, searched } }`, because a listed file that is
  missing is a mistake, not an option. `searched` lists the extensions tried, so a
  `dev.redis.json` with the `json` format not enabled explains itself.

**Cycles.**

- A depth-first walk with an on-stack set rejects any cycle, including any path back to the root.
- It fails with `Include { origin, reason: Cycle { chain } }`. `chain` lists the origins along the
  cycle and repeats the first, for example `dev.redis.toml → dev.caching.toml → dev.redis.toml`.
- Origins only. Never a value.

**Groups and order.** The layers are the **root group**, followed by one **group per profile**,
in profile order.

- A group is the include closure of its file, in **post-order of a depth-first walk**:
  - includes are visited in declaration order;
  - a node is emitted after all of its own includes;
  - a node already emitted in the group is skipped.
- So every dependency sits below every file in the group that includes it, and the including file
  overrides its includes.
- **Diamonds.** A file shared by several includers in one group is loaded once, at the point
  where the walk first finishes it. That point is below all of its includers.
  - Example: the root includes `[a, b]`, `a` includes `[c]`, and `b` includes `[d, c]`.
  - The group is `c, a, d, b, root`.
- **Across groups: a shared include merges again (owner's rule).** When a later profile includes a
  file that the root or an earlier profile already loaded, the file merges again in the later
  profile's group.
  - Each profile brings its whole include closure, merged above everything before it.
  - "Profiles always override in the order given" therefore holds for a profile and its
    dependencies alike, and no later dependency sits below an earlier profile.
  - The "already emitted" set is per group, not per run.
  - **Documented consequence.** Suppose `debug` sets `level = "debug"` over its include `logging`
    (`level = "info"`), and `eu` also includes `logging`. Then `debug, eu` ends with `level =
    "info"`. `eu`'s closure re-applies `logging` above `debug`, so `eu` overrides `debug` with
    everything it brings. An application that wants `debug` to win lists it last.
- **Repeated profiles.** A repeated profile (`dev, eu, dev`) gets a group at each position, as
  the baseline pins.

Worked example, with root `dev.toml`, pattern `"{base}.{name}"`, profiles `[eu]` and key
`include`:

| File | `include` |
| --- | --- |
| `dev.toml` | `["redis"]` |
| `dev.redis.toml` | `["caching"]` |
| `dev.caching.toml` | `[]` |
| `dev.eu.toml` | `["caching"]` |

Layers, lowest first: `dev.caching`, `dev.redis`, `dev` | `dev.caching`, `dev.eu`.

If `dev.caching.toml` listed `redis`, the load would fail with the chain `dev.redis.toml →
dev.caching.toml → dev.redis.toml`.

**Caps:**

- **Depth.** A node first reached more than `include_depth` levels below the root or a profile
  fails with `Include { origin, reason: TooDeep { limit } }`. The default depth is 8 (my call);
  the previous draft's 4 was tight for redis → caching → … chains.
  - **The depth is clamped to 32 (coordinator's ruling, 2026-12-01).** Each level costs a round,
    so a depth of `d` takes about `d + 3` of the 64 rounds; with the clamp, a chain too deep
    always fails as `TooDeep` before the engine's `RoundLimit`. The maximum is a private
    constant: the docs name it, and `TooDeep { limit }` reports it.
- **Count.** More than `MAX_INCLUDES = 256` distinct included files in one run fails with
  `TooMany { limit }` (my call). This bounds a wide, shallow graph that the depth cap does not.

**The `include` key** is removed from every file's merged copy (`layer_without`) (my call).

- It is plan metadata, not configuration.
- Merged, the arrays would replace one another and leave a meaningless value in the tree.
- `Round::previous` still shows each file as read.

**Watching.** Every candidate of every node gets a `WatchHint::File`, present or not. A
`dev.redis.yaml` created later is therefore picked up on the next reload.

### Edge cases

| Case | Behaviour |
| --- | --- |
| A profile name with no file | Skipped: profile files are optional, as today and in Spring. A `require_profiles` switch is additive and deferred until someone needs it (#12: only ship concepts with real users). |
| The same profile listed twice (`dev, eu, dev`) | Merged again at each position, with its include group (a baseline row). |
| An environment name with no file | `InvalidSelection { reason: NoFile }` (see Environments). |
| An include whose only file has a format that is not enabled | Invisible to the search, so `Include { reason: Missing { name, searched } }`. Its message lists the extensions tried. |
| Two enabled formats match one name (`dev.redis.toml` and `dev.redis.yaml`) | Both are read and layered in search order, so the later format wins a clash. Their include lists are concatenated. This is today's rule for `application.toml` and `application.yaml`, now applied to every node. |
| A file extension in another case (`APP.TOML`) | Not a candidate: extensions match exactly, as today. |
| Names that differ only in case on a case-insensitive file system | Two nodes, because identity is the resolved stem string (no canonicalization, my call). The file may be layered twice, or form a cycle through two spellings. The depth and count caps still guarantee termination, and a cycle through two spellings is still reported. |
| Symlinks | Followed when reading, as today. Identity is not canonicalized, so two names linked to one file are two nodes. A watcher observes the link's directory: Kubernetes ConfigMap mounts, which swap a `..data` link in the same directory, are seen; edits to a target in another directory are not. |
| An include path that escapes the directory | Impossible by construction. A name may not contain `/` or start with `.`, and a pattern may not be absolute or contain `..`, so every stem stays under the root's directory. A symlink inside the directory may point elsewhere; that is the operator's choice. An exact root may be anywhere, since the application chose it. |
| An include list that changes | Every reload starts again from the root. It re-reads every include list and rebuilds the graph, so an added include is read and a removed one is no longer merged. The committed watch hints follow, and #7's driver re-arms when they change. |
| An include added but its file not created yet | That reload fails with `Missing` and keeps the live value. Its hints are still watched (see [Reload](#reload)), so creating the file triggers the next reload. |
| Placeholders in an `include` value | Resolved against that file and the resolver chain, like `BaseKey`. A provider failure is `Provider { key }`. An async-only provider (#8) fails a synchronous load with its typed error. |
| The root's directory does not exist | `Files::new` finds nothing and loads an empty tree, as today. An exact root that is missing is `MissingSource`. |

### Reload

- **The load's final plan state is stored.** At load, the engine runs the plan in `Phase::Load`,
  and the run's final state becomes the stored plan. For `ProfilePlan` that state holds the frozen
  selection, so the selection is fixed by data, not by a flag on the manager.
- **A reload runs the stored plan again.** `ConfigManager::reread`, called by
  `StagedReload::prepare`, clones the stored `BoxedPlan<S>`. It runs the clone in
  `Phase::Reload` with the manager's resolver chain, under the same `S`.
  - `ProfilePlan` keeps its selection unless `reselect_on_reload` is set.
  - Includes are always re-read, since they are data in files.
- **Every source is requested again.** So a profile file created after the load is read, and an
  optional file deleted since is skipped.
  - This is exactly the #17/#18 behaviour, now general to every plan.
  - An exact root stays `Required`, so deleting it fails every reload and keeps the live value
    (a baseline row).
- **A reload never adopts its run's final plan state (my call).** The stored plan stays the
  load's plan, so a reload with `reselect_on_reload` does not change what the next reload starts
  from.
- **Concurrent stages each clone the plan,** so `Shared.manager` stays immutable. The reloader's
  lock-free model is unchanged.

The reloader's committed state changes from file paths to origins, and gains the watch hints:

```rust
pub(crate) struct State {
    pub(crate) root: Arc<ConfigValue>,
    pub(crate) sources: Arc<[Origin]>,       // was Arc<[PathBuf]>
    pub(crate) watch: Arc<[WatchHint]>,      // new: every requested source's hint, deduplicated
    pub(crate) generation: u64,
    pub(crate) bindings: Vec<Bound>,
}

impl<S: FormatSet> Reloader<S> {           // `Reloader<S = Enabled>`, `StagedReload<S>`
    pub fn new(manager: ConfigManager<S>) -> Self;
    pub fn sources(&self) -> Vec<Origin>;        // was Vec<PathBuf>
    pub fn watch_hints(&self) -> Vec<WatchHint>; // returns `State.watch`
}
```

- **`StagedReload::is_empty`** still compares the root and the sources. A new file that changes
  no value still commits as a source change (a baseline row).
- **An in-memory manager** now reports `[Origin::Memory("<in-memory>")]` from `sources()`
  instead of `[]`. It has no watch hint, so a watcher ignores it.
- **#7 coordination.** #7 defines `ReloadTarget::watch_hints()`, `WatchHint::File`, and the
  re-arming of watchers after every reload whose hints changed. Its `Reloader::watch_hints()`
  maps the committed sources to `File` hints. PR 6 changes that to return `State.watch`, the
  hints of every requested candidate, absent ones included, and adds `WatchHint::Dir`. No #7
  signature changes.
- **Hints of a failed reload are watched (owner's rule).** The engine collects hints up to the
  point where a run fails, and a failed run reports them.
  - The reloader keeps the last failed run's hints beside the committed `State.watch`, and
    `Reloader::watch_hints()` returns the union, deduplicated.
  - The next successful reload clears them.
  - So when a reload fails because an added include has no file yet, the missing file is still
    watched, and creating it triggers the next reload.
  - Failed hints live beside `State`, in their own `ArcSwap`, not in the committed state. They
    are never part of `StagedReload::is_empty` or of a commit.
- **#7's side is not redesigned here.** These parts belong to #7:
  - both drivers re-arm after every reload attempt (`Ok`, `Err` or a caught panic) when the hints
    changed;
  - a follow-up reload is queued after a commit or a failure whose hints changed the armed
    set, never after a panic. A follow-up that leaves the set unchanged queues nothing, so a
    broken config cannot loop (coordinator's ruling, 2026-12-01; PR 9);
  - `ReloadRequests::rearm()`, which `NotifyWatcher` calls when a watched ancestor directory
    changes, so a directory created later is picked up even when the hints do not change.

  This design only supplies the hints those parts consume.

## Errors

`ConfigError` keeps its owner (`managed`) and its rules: typed sources, no resolved values, no
upwell names. The changes:

| Variant | Change | Message |
| --- | --- | --- |
| `Io { path, source }` | unchanged: a file exists but cannot be read | unchanged |
| `Parse { origin, source }` | `path: PathBuf` → `origin: Origin` (an in-memory document reports `<in-memory>`, as today) | `failed to parse config source '{origin}': {source}` |
| `UnsupportedFormat { path }` | unchanged: an exact file whose extension no format claims | unchanged |
| `MissingSource { origin }` | **new**: a required source is absent | `required config source '{origin}' is absent` |
| `Source { origin, source }` | **new**: a custom source failed; the boxed cause follows the `ProviderError` rule (no values) | `failed to read config source '{origin}': {source}` |
| `RoundLimit { limit }` | **new** | `config plan did not finish within {limit} rounds` |
| `UnknownProbe` | **new**: a plan layered a probe from another run | `config plan layered a probe it did not read in this run` |
| `InvalidSelection { key, reason }` | **new**: `reason: SelectionError` (`InvalidName { position }`, `NotAList`, `RootFile { position }`, `MultipleEnvironments`, `NoFile`, `BaseKeyForEnvironment`), `Copy`, `#[non_exhaustive]` | `invalid selection from '{key}': {reason}` |
| `Include { origin, reason }` | **new**: `origin` is the including file; `reason: IncludeError` (`Missing { name, searched }`, `InvalidName { position }`, `NotAList`, `Cycle { chain: Vec<Origin> }`, `TooDeep { limit }`, `TooMany { limit }`), `#[non_exhaustive]` | e.g. `include cycle: a → b → a`; `'{origin}' includes '{name}', which matches no file` |
| `Provider { key, source }` | unchanged; its doc says "a load-time key, such as a profile selector" instead of naming `UPWELL_PROFILES` | unchanged |

- **`PatternError`** (from `FilePattern::new`) and **`InvalidName`** (from `FilePattern::stem`
  and `Files::named`) are small standalone error types. They are raised before any load, owned by
  the pattern module, and never nested in `ConfigError`.
- **The selection and include variants are unconditional (my call),** even though only the
  `profiles` feature produces them. Gating enum variants on a feature makes downstream matches
  feature-dependent for no benefit.
- **A required file that is absent becomes `MissingSource`, not `Io { NotFound }`.** One rule for
  every kind of source is worth more than keeping that one `Io` case.
- **Include names appear in messages, profile names do not.** Include names come from files and
  name files, and the owner allows them. Profile names can come from the environment, so they
  stay out, as before.
- **`ReloadError::Load` nests every one of these unchanged.** The nesting diagram in the
  error-ownership design gains `ConfigError ──Source──▶ cause`.

## Features

| Feature | Default | Adds |
| --- | --- | --- |
| `toml` | on | `format::toml`, `Toml`, and `Toml` in `Enabled` |
| `yaml` | off | `format::yaml`, `Yaml`, and `Yaml` in `Enabled` |
| `json`, `json5`, `ron` | off | `Json`, `Json5`, `Ron`, each in `Enabled` |
| `sonic-rs` | off | `SonicJson`, in `Enabled` ahead of `Json` |
| `profiles` | off | `ProfilePlan`, `Select`, `Selector` |
| `dirs`, `derive` | unchanged | unchanged |

The `watch` and `tokio` features come from #7 (#32).

`just features` builds no features, then each non-format feature alone. The format features
run only with none and with all of them (`just test`, `just lint`), the owner's decision on #38:
a combination that fails is expected to come in as an issue. PR 1 first added the powerset of the
format features; that was trimmed once the formats grew to six.

`FilePattern`, `Files`, the format-set machinery and the error variants are not gated. They are
the primitives every application uses, and none of them has a dependency.

## Migration

| Today | After | In aquifer? |
| --- | --- | --- |
| `ConfigManager<F>`, `Dynamic`, `into_dynamic()`, `format()`, the `FormatId` enum, `Format::{ID, parsers}` | `ConfigManager<S = Enabled>`; static `Format`, `FormatSet`, `Cons`/`Nil`, tuples, `Enabled`; `FormatId(&'static str)` | removed / replaced |
| `ConfigManager::<Toml>::from_str(text)` | unchanged: the first format of the set parses it | kept |
| `ConfigManager::empty()` | unchanged | kept |
| `load_in(dir, profiles)` | `ProfilePlan::new(Files::new(dir, "application"), FilePattern::new("{base}-{name}")?).profiles(Select::all([Given(profiles), Env("UPWELL_PROFILES")]))` | **removed**; upwell's adapter configures the primitives |
| `load_in_with_resolvers(dir, profiles, chain)` | the same plan with `builder().resolvers(chain)` | removed (adapter) |
| `load_in_explicit(dir, profiles)` | the same plan with `Select::given(profiles)` | removed (adapter) |
| `load_file(path, profiles)` | `ProfilePlan::new(Files::exact(path), pattern).profiles(Select::given(profiles))` | removed (adapter) |
| `load_from(&dirs, profiles)`, `load_from_with_resolvers` | `builder().directories(&dirs).plan(…Files::new(dirs.config_dir(), …)…)` | removed (they consulted `UPWELL_PROFILES`) |
| any loader on `ConfigManager::<Toml>` (or another set) | the same plan through `builder().formats::<Toml>()` | removed with the loaders |
| `with_resolvers`, `with_resolver`, `with_config`, `with_declared`, `register_binding`, `with_directories`, `get*`, `contains` | unchanged, generic over `S` | kept |
| `sources() -> &[PathBuf]`, `Reloader::sources() -> Vec<PathBuf>` | `-> &[Origin]` / `Vec<Origin>`; plus `watch_hints()` | changed |
| `format::toml::{from_str, from_toml}`, `format::yaml::{from_str, from_yaml}` | `Toml::parse(text)`, `Yaml::parse(text)`; the `from_*` normalizers become crate-private | changed |

The README example becomes:

```rust
let manager = ConfigManager::load(Files::new("config", "app"))?;
```

## The Upwell adapter (aquifer#14)

Upwell loads config on two paths today:

- **The CLI bootstrap.**
  - Upwell picks the path from `--config`, then `UPWELL_CONFIG`, then the default, then
    `Dir<Config>`.
  - It computes the profiles itself: from the CLI if given, else from `UPWELL_PROFILES` in the
    process environment, else the defaults.
  - It then calls `ConfigManager::<Dynamic>::load_in_explicit(dir, profiles)` for a directory, or
    `load_file(path, profiles)` for a file.
- **`finalize_config`.** When no source was supplied, upwell calls `ConfigManager::load_in(dir,
  &[])`: `Dynamic`, with `UPWELL_PROFILES` resolved through the default environment chain.

The adapter enables `toml`, `yaml` and `profiles`, and keeps every one of those names over the
public primitives:

```rust
// upwell-config (the adapter), not aquifer.
use aquifer::{ConfigError, ConfigManager, FilePattern, Files, ProfilePlan, ResolverChain, Select, Selector};

const BASE: &str = "application";
const PROFILES: &str = "UPWELL_PROFILES";

fn profiles_beside(root: Files) -> ProfilePlan {
    let pattern = FilePattern::new("{base}-{name}").expect("a valid pattern");

    ProfilePlan::new(root, pattern)
}

/// Today's `load_in`: `UPWELL_PROFILES` (through the chain) first, then `explicit`.
pub fn load_in_with_resolvers(
    dir: &Path,
    explicit: &[String],
    resolvers: ResolverChain,
) -> Result<ConfigManager, ConfigError> {
    let select = Select::all([Selector::Given(explicit.to_vec()), Selector::Env(PROFILES.into())]);

    ConfigManager::builder()
        .resolvers(resolvers)
        .plan(profiles_beside(Files::new(dir, BASE)).profiles(select))
        .load()
}

/// Today's `load_in_explicit`: the CLI already settled the profiles.
pub fn load_in_explicit(dir: &Path, profiles: &[String]) -> Result<ConfigManager, ConfigError> {
    ConfigManager::load(profiles_beside(Files::new(dir, BASE)).profiles(Select::given(profiles)))
}

/// Today's `load_file` (`--config <file>`): a required root and its `<base>-<profile>` siblings.
pub fn load_file(path: &Path, profiles: &[String]) -> Result<ConfigManager, ConfigError> {
    ConfigManager::load(profiles_beside(Files::exact(path)).profiles(Select::given(profiles)))
}
```

Why this reproduces today's behaviour:

- **Formats.** The builder's default set is `Enabled`, which is today's `Dynamic`, in the same
  parser order.
- **Patterns.** `"{base}-{name}"` against `application`, or against an exact file's stem, gives
  today's sibling names. Upwell configures no environment and no includes, so nothing new is
  read.
- **File names and formats.**
  - In a directory, each stem is searched over every enabled extension, in parser order, all
    optional, so a directory with no files (or no directory at all) loads an empty tree.
  - With `--config <file>`, the file is required and checked for a supported extension before
    it is read (`UnsupportedFormat`). Its siblings use only its own extension and parser, because
    an exact root narrows the candidates.
- **Profile names.** `Given` names are used verbatim, as today's explicit list is (no trimming).
  `Env` entries are split on `,`, trimmed and filtered for empties, as `resolve_profiles` does.
- **Profile order.** `Select::all` puts the `UPWELL_PROFILES` names before the explicit ones, so
  an explicit profile wins a clash. Entries are trimmed and empty ones dropped.
- **Resolver failures.** A resolver failure is `ConfigError::Provider { key: "UPWELL_PROFILES" }`,
  as today.
- **Reloads.** The selection is frozen at load, and a reload repeats the file search.
- **What stays in upwell.** These stay in upwell, unchanged:
  - its CLI precedence (`effective_profiles`: CLI, then `UPWELL_PROFILES`, then defaults);
  - its `--config` and `UPWELL_CONFIG` handling;
  - the choice between a directory and a file (`is_dir`, `is_file`, `MissingConfigPath`);
  - `with_directories`.
- **What a reload freezes.** As today, a reload freezes the profile list (`UPWELL_PROFILES` is
  not consulted again), the format set and the resolver chain. It repeats the file search.
- **Upwell's test sites change mechanically:**
  - `ConfigManager::<Toml>::from_str(t)` and `ConfigManager::<Toml>::empty()` keep compiling;
  - `ConfigManager::<Toml>::from_str(t).into_dynamic()` becomes `ConfigManager::from_str(t)`,
    since `Toml` is the first format of `Enabled`;
  - `config_source<F>(ConfigManager<F>)` becomes `config_source(ConfigManager)` (`Enabled`),
    or stays generic as `config_source<S: FormatSet>(ConfigManager<S>)`.
- **The only behaviour difference** is [name validation](#names).

## The baseline

The baseline keeps every table row. Only `tests/baseline/harness.rs` changes, as its design
intended:

- **`load_dir`** builds the adapter's plan above, with the existing `MapResolver` chain.
  - The harness's `Formats::Toml` maps to `builder().formats::<Toml>()`.
  - The harness's `Formats::Dynamic` maps to the default `Enabled`.
  - The harness enum keeps its name: the table files name `Formats::Toml` and
    `Formats::Dynamic`, and no table may change. With the crate's `Formats` gone there is no
    clash.
- **`load_exact` and `Reload::open_exact`** use `ProfilePlan::new(Files::exact(path), pattern)`
  with `Select::given`. `Reload::in_memory` uses `ConfigManager::<Toml>::from_str(text)`.
- **`Reload::sources`** maps `Origin::path()` to file names.
- **`failure`** maps `ConfigError::MissingSource` to `Failure::Io`. The two rows that require an
  exact root keep their expected `Failure::Io`: the file is not there, and only the variant
  moved.
- **The unit test `from_str_without_a_parser_is_an_unsupported_format`** stays:
  `ConfigManager::<Nil>::from_str` has no format to parse with.
- **The harness needs the `profiles` feature.** Its target is gated on it, and `just test` runs
  with all features.

New tests come with the PRs that add the behaviour:

- **Engine.**
  - The round cap.
  - Deferred reads and request order.
  - `previous` scoped per plan in a `Chain`.
  - `Phase`.
  - Absent required versus optional sources.
  - Watch hints for absent files, and deduplicated hints.
  - Probe and layer: a layered probe is not read again (a counting source), it can be layered
    twice, and a stale probe fails with `UnknownProbe`.
- **Plans.** Dynamic `Sources` and `Plans`.
- **Formats.**
  - A third-party format, defined in the test, read through `Files` and through `File::new`.
  - `Cons<MyToml, Enabled>` replaces `.toml` parsing.
  - Duplicate ids are dropped.
  - `tests/format_set.rs` compiles and loads under every entry of `just features`.
- **`FilePattern`.**
  - Placeholders, escapes, and `/` segments.
  - Rejected templates: missing or repeated `{name}`, an unknown placeholder, `..`, an absolute
    template.
  - Name validation.
  - Candidates follow the formats' extensions.
- **`ProfilePlan`.**
  - Selection: `first` versus `all`; `BaseKey` read only from the root; a profile resolving to
    the root; `Given` verbatim and `Env` trimmed.
  - Environment: it selects the root; a missing environment file, several names, and `BaseKey`
    are rejected; it is frozen on reload.
  - Exact root: profile siblings use only the root's extension and format.
  - Each row of [Edge cases](#edge-cases) that is not covered above, including symlinked files
    and an include list edited between reloads.
  - Reload: the frozen selection, and `reselect_on_reload`.
  - Failed-reload hints (PR 6):
    - a failed reload's hints appear in `Reloader::watch_hints()` beside the committed ones;
    - the next success clears them;
    - they never change `is_empty` or a commit.
  - Includes:
    - the worked example's order;
    - the diamond `c, a, d, b, root`;
    - cross-group re-merge: `debug, eu`, both including `logging`, ends with `level = "info"`;
    - a cycle through the root, and a cycle between includes, each with its chain;
    - a missing include, the depth cap and the count cap;
    - the `include` key stripped from the tree;
    - each file read once (a counting format);
    - watch hints for absent candidates.

## Compatibility with related issues

- **#5.** `Round::get` is the only serde-bound call that plans use, and it switches to
  `FromConfig`.
- **#7.**
  - `ReloadTarget::watch_hints()` and `WatchHint::File` come from #7, and the trigger settings
    on the manager are removed there.
  - PR 6 changes what `Reloader::watch_hints()` returns and adds `WatchHint::Dir`, both additive.
  - The union with a failed run's hints feeds #7's re-arm after every attempt, and its
    `ReloadRequests::rearm()` covers ancestor directories. Both are #7's.
- **#8.**
  - Requests are read between rounds, so `load_async` can fetch one round's requests (pushes and
    probes) concurrently while `Plan` stays synchronous.
  - Layering a probe needs no I/O.
  - An `AsyncSource` is pushed through a feature-gated `Requests::push_async`. A synchronous
    `load` of a plan that pushed one fails with a typed error, never by blocking.
- **#9.** No origin, hint, selection error or log carries a value. Profile names are logged only
  at `debug`, as today.
- **#11.** No companion crate is needed: formats and profiles are features (owner, Q2 and Q3).
  The feature matrix is covered under [Features](#features).
  The `AGENTS.md` line "Heavy dependencies go to companion crates" and its examples
  (`aquifer-toml`, `aquifer-yaml`, `aquifer-profiles`) are updated in PR 1 to say that formats
  and profiles are features.
- **#12.** See [Loading primitives](#loading-primitives-files-and-filepattern-4-owner-q1). Every
  builder method here is additive. "Only ship concepts with real users" is why `require_profiles`,
  `optional:` includes and in-file profile sections are deferred.
- **#14.** See [The Upwell adapter](#the-upwell-adapter-aquifer14).
- **#15.** The design note can summarize this doc. Nothing here depends on the 1.0 decision.

## Implementation PRs

The work is a linear stack of GitHub stacked PRs. Each PR is based on the one below it and
targets `release/stable-api` once its base merges.

- The owner's guideline is about 500–1000 changed production lines per PR, not counting tests
  and docs. The estimates below are production lines only.
- Every PR builds and passes `just check` on its own, and the baseline stays green throughout.
  The "Compiles because" line says what keeps it so.

| # | PR | Est. lines |
| --- | --- | --- |
| 1 | `feat(format): static format sets and an open FormatId` (#2) | ~550 |
| 1b | `feat(format): json, json5, ron and sonic-rs` (#2) | ~500 |
| 2 | `refactor(sources): a private plan engine` (#3) | ~600 |
| 3 | `refactor(sources): Files, FilePattern and a private profile plan` (#3, #4) | ~450 |
| 4 | `refactor(manager): split the manager module (move only)` (#3) | ~750 |
| 5a | `feat(sources): public sources and plans` (#3, #4) | ~800 |
| 5b | `feat(sources): composition plans and the manager builder` (#3, #4) | ~600 |
| 6 | `feat(reload): origins and watch hints from plans` (#3, #7) | ~350 |
| 7 | `feat(profiles): ProfilePlan behind the profiles feature` (#4) | ~700 |
| 8 | `feat(profiles): includes as a dependency graph` (#4) | ~650 |
| 9 | `fix(reload): follow up a failed reload whose watch hints changed` (#7), stack PR 11 | ~20 |
| later | `feat(format): render config trees back to text` (#2) | ~400 |

The previous draft's PR 1 (engine plus `Files`) is split into 2 and 3, and its PR 3 (public
API, `F` removal and reload) into 4, 5 and 6. Each of those would have been about 1000–1600
lines.

**The rework onto the static set (owner, 2026-12-01).** The list below is the plan as first
written. Wherever it says `AnyFormat`, `Formats`, `Formats::enabled()`, "drop `F`" or `parse`,
read the rulings under [How formats compose](#3-how-formats-compose-and-how-f-goes-away)
instead:

- PR 1 ships the static set itself (no `AnyFormat`, no `Formats`), and PR 1b the extra formats.
- PRs 2 and 3 run the engine as `run::<S, P>` and search `Files` with `S::extensions()`.
- PR 4 is the move-only split of the manager module; `ConfigManager<S = Enabled>` stays.
- PR 5 is split in two: 5a publishes the sources and plans, 5b adds `Chain`, `Sources`,
  `BoxedPlan<S>`, `Plans<S>` and `ConfigManagerBuilder<P, S = Enabled>` and moves the
  baseline harness to the builder.
- PRs 6 to 8 take `S` from the manager or the run. PR 7 also removes the legacy loaders'
  `PROFILES_KEY`, and adds `profiles` to the non-format features of `just features`.

1. **Format sets.**
   - Adds `Format`, `FormatId`, `AnyFormat`, `FormatSet`, `Cons`, `Nil`, the tuple sets,
     `impl_set!`, `Enabled` and `Formats`.
   - `format::toml` and `format::yaml` become the feature-gated homes of `Toml` and `Yaml`.
   - `format()` and the `FormatId` enum go.
   - Also updates `AGENTS.md` and `tests/format_set.rs`.
   - *Compiles because:* `ConfigManager<F>` keeps its parameter, temporarily bound by
     `FormatSet`. `Toml` and `Yaml` get concrete `FormatSet` impls, and `Dynamic` becomes an
     alias of `Enabled`, so `ConfigManager::<Toml>` and `ConfigManager::<Dynamic>` still compile.
     PR 4 removes these.
2. **Private plan engine.**
   - Adds the crate-private `Source`, `File`, `Memory`, `Origin`, `Presence`, `Plan`, `Round`,
     `Read`, `Probe`, `Requests`, `Flow`, `Phase`, `Nothing`, `Chain` and `Single`.
   - Adds the run loop with `MAX_ROUNDS` and probe-then-layer.
   - *Compiles because:* today's `Discovery` becomes one private plan that pushes the same files
     in the same order, so the engine is live code from the start (no `dead_code`) and the
     public API is unchanged.
3. **`Files`, `FilePattern` and a private profile plan.**
   - Adds `Files` (`new`, `named`, `exact`, with the exact-root narrowing) and `FilePattern`
     with `PatternError` and `InvalidName`.
   - Adds a private profile plan (`Given` and `Env` over `"{base}-{name}"`), which replaces
     `Discovery`.
   - *Compiles because:* everything is still crate-private behind the existing loaders.
4. **Drop `F`.**
   - Removes `F`, `Dynamic`, `into_dynamic` and the temporary impls from PR 1.
   - The manager stores `Formats`, and `parse` replaces `from_str`.
   - The call-site changes across about 14 files are mechanical.
   - *Compiles because:* the legacy loaders keep their names and behaviour, now over
     `Formats::enabled()`.
5. **Public sources, plans and the builder.**
   - Publishes the types from PRs 2 and 3, plus `Sources`, `Plans`, `BoxedPlan`,
     `ConfigManagerBuilder<P, S = Enabled>` and `ConfigManager::load`.
   - Adds the error variants of this design, except the selection and include ones.
   - Adds the precedence docs and the README example.
   - *Compiles because:* `load_in*`, `load_file` and `load_from*` stay as `#[doc(hidden)]`
     wrappers over the private profile plan, so upwell and the baseline keep compiling.
6. **Reload origins and hints.**
   - `State` gains origins and `watch`, and `Reloader::sources` returns `Vec<Origin>`.
   - `Reloader::watch_hints()` returns `State.watch` unioned with the last failed run's hints,
     which the next success clears.
   - Adds `WatchHint::Dir`.
   - *Compiles because:* #7's `ReloadTarget::watch_hints()` signature is unchanged. Only
     `Reloader`'s implementation and the `sources()` callers change, in this PR.
   - **As shipped:**
     - Also lands `Source::watch`, `Requests::watch` and `ConfigManager::watch_hints()`.
     - `NotifyWatcher` gains a `Dir` arm: it watches the directory itself (or its nearest
       existing ancestor), and any event on one of its entries matches.
     - A plan's own hints sit beside the request queue, so a round that only watches costs a
       `Chain` no round.
     - A failed run reports the hints recorded before the failure, including the failing
       source's own hint and the `watch` hints of a round that returned an error.
     - A failed binding also records its run's hints as the failed reload's. Any `Ok` commit
       clears them; `Stale` neither records nor clears.
     - An empty commit adopts changed hints and keeps its generation, so an absent file a plan
       newly requests is watched even when the tree and the sources are unchanged.
7. **`ProfilePlan`.**
   - Adds the `profiles` feature, off by default.
   - Adds a public `ProfilePlan` (root, `environment`, profiles, `reselect_on_reload`), `Select`
     and `Selector`.
   - Adds name validation and `InvalidSelection`.
   - Deletes the hidden legacy loaders, and moves the baseline harness to `ProfilePlan`.
   - *Compiles because:* the harness and the doc examples move in this PR, and the harness
     target requires `profiles`.
   - After this PR, upwell#14 has every piece it uses.
   - **As shipped:**
     - `ProfilePlan`, `Select` and `Selector` are re-exported at the crate root as well as
       under `aquifer::sources`, as the adapter above imports them. `SelectionError` is at the
       root, ungated, beside `ConfigError`.
     - A plain selection costs one round: with no environment and no `BaseKey`, round 0
       selects, then pushes the root and every profile. Otherwise round 0 probes the root, and
       round 1 checks the environment's file, reads the `BaseKey` from the root's probes
       (merged in search order), layers them and pushes the profiles. The profile probes and
       the final layering round arrive with includes (PR 8), which need them.
     - A `Select` with a `BaseKey` anywhere waits for the root, even when an earlier selector
       of `first` would win, so no selector is resolved twice.
     - `InvalidSelection`'s `key` is the selector's key, or `<given>` for a `Given` list. A
       `position` counts one selector's entries from 0, empty comma-separated entries
       included. An environment name is checked like a profile name.
     - A `BaseKey` array is used verbatim, like `Given`; a string is split and trimmed like
       `Env`. Any other value, an array holding a non-string included, is `NotAList`.
     - The environment root reuses `Files`'s profile naming with the pattern `"{name}"`, so
       an exact root keeps its extension and format, and its candidates are optional until
       round 1 reports `NoFile`.
     - The baseline suite is `#![cfg(all(feature = "toml", feature = "profiles"))]` rather
       than a `[[test]] required-features` entry, like its existing `toml` gate.
     - `NotAList` ships here (a `BaseKey` of another type); `Include` and `IncludeError` stay
       in PR 8.
8. **Includes.**
   - Adds `includes` and `include_depth`.
   - Adds graph discovery, cycle rejection, group ordering with per-group re-merge, the caps,
     and key stripping.
   - Adds `ConfigError::Include` and `IncludeError`.
   - *Compiles because:* it is purely additive on top of PR 7.
   - **As shipped:**
     - The graph lives in a private `profile/graph.rs`. A node is a resolved stem path, so a
       name reached from several files is one node, read once per run.
     - PR 7's one-round path stays for a plain selection with no include key. Otherwise round
       0 probes the root and the known profiles, every later round records what the last one
       probed and probes the includes it lists, and the round that probes nothing new orders
       and layers everything. Round 1 also checks the environment's file and reads a
       `BaseKey`, as in PR 7, then probes the profiles it selected.
     - Every profile group's walk starts with the root on its stack, so a profile that
       includes the root is a cycle, `root → profile → root`, like an include of the root.
     - `Cycle`'s message names each file by its file name, joined by `→`. The other reasons
       read as predicates of the including file: `'dev.toml' includes 'redis', which matches
       no file (searched: toml, yaml)`. Include names may appear, since they come from files;
       values never do.
     - A string include is one name, not split on commas (unlike a `BaseKey` string). An
       array is verbatim; any other value, an array holding a non-string included, is
       `NotAList`. Placeholders resolve as in `Round::get`.
     - The include key is a top-level key, the one `layer_without` strips.
     - `TooDeep`'s `origin` is the file whose include would pass the depth; `TooMany`'s is
       the file whose include would be the 257th.
     - `Missing` is checked once discovery ends, so a missing include still has its
       candidates watched, and a later reload that creates one succeeds.

9. **A follow-up after a failed reload (#7).** Added after the stack's review, on top of PR 8 (stack PR 11).
    - Until then a failed reload re-armed with its hints but queued no follow-up, so a file
      created between the failure and the re-arm, such as the missing include that made the
      reload fail, was never seen.
    - Both drivers now follow up once after a failure, as after a commit, when the armed hint
      set changed. A failed follow-up with unchanged hints queues nothing, so it cannot loop.
      A panic still re-arms without a follow-up: a panicking target is a bug, not data.

Environments need no PR of their own: selecting the root is a few lines in PR 7, and extras are
includes (PR 8).

## Issue coverage

Each bullet of #2, #3 and #4, and where this design answers it. **Done** marks the rows
that stack #40 ships, with the includes rows completed by PR 8.

| Issue | Bullet | Status |
| --- | --- | --- |
| #2 | Open the format identifier (string or `&'static str`) | Done: `FormatId(&'static str)` |
| #2 | A source carries its parser; the extension is only a default | Done: `File::new(path, format)`, `Files::exact(…).format(f)` |
| #2 | TOML and YAML behind features or companion crates | Done: feature-gated modules (owner, Q2) |
| #2 | Optional `Format::render` | Done: the separate `Render` trait and `RenderSet`, placeholders written as their source text |
| #3 | `Source`: a `ConfigValue`, its parser, an origin (file, memory, custom), watch hints, required or optional | Done: `Source`, `Origin`, `WatchHint`, `Presence` |
| #3 | Layer order is precedence, and documented | Done: [Layers and precedence](#layers-and-precedence) |
| #3 | `Plan` runs in rounds, sees the merged tree, returns more sources or stops | Done: `Round::merged`, `Requests`, `Flow`. Sources go into a sink rather than a return value, so #8 can fetch a round concurrently. |
| #3 | Capped round count | Done: `MAX_ROUNDS` |
| #3 | Cycle detection | Done (PR 8) in the include graph. Deliberately not engine-wide, because repeated sources are legitimate. |
| #3 | Knows initial load versus reload | Done: `Phase` |
| #3 | Static dispatch where cheap; `Vec<Box<dyn Source>>` fallback | Done: typestate builder; `Sources`, `Plans` |
| #3 | Erase the plan once at the manager boundary | Done: `BoxedPlan<S>`; the format set stays a type (owner, 2026-12-01) |
| #3 | Replace `F: Format` on the manager | Done: `ConfigManager<S: FormatSet = Enabled>` |
| #4 | `Files`: directory plus stem, configurable | Done: `Files::new`, `named`, `exact`, `FilePattern` (owner, Q1) |
| #4 | `ProfilePlan`: configurable naming and variable name | Done: `FilePattern`, `Selector::Env(key)` |
| #4 | Environment (exactly one, `dev.toml` plus extras) distinct from additive profiles | Done (PR 8): `environment` selects the root; extras are its includes, listed by name rather than by directory |
| #4 | Precedence: CLI, then environment, then a reserved base-layer key | Done: `Select::first([Given, Env, BaseKey])` |
| #4 | Honour the active selection only from the base layer | Done: `BaseKey` reads the root file only |
| #4 | `include` from selected files with a depth cap | Done and widened (PR 8): every loaded file may include (owner, Q4); depth and count caps |
| #4 | The `dev-*.toml` hazard | Done: no globbing; a pattern substitutes listed names only |
| #4 | Selection frozen on reload unless opted in | Done: `reselect_on_reload` |
| #4 | Apps without profiles pay nothing | Done: the `profiles` feature is off by default; a `ProfilePlan` with no selection costs what `Files` costs |

## Open questions for the owner

None.
