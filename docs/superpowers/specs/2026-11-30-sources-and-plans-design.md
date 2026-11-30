# Layers, sources and plans (aquifer#2, #3, #4)

Status: draft, awaiting the owner's approval. Nothing here is implemented yet.

## Intent

Aquifer decides today how configuration files are found: the stem `application`, the
`application-<profile>` siblings, the `UPWELL_PROFILES` variable and the set of formats are
hard-coded, and the format set is a type parameter on `ConfigManager<F>`. That is upwell's
convention living in a crate that must stay usable by projects that have never heard of
upwell.

This design moves those decisions to the application. The core reads **sources** in the order a
**plan** asks for them, and merges them into one tree. Upwell's convention becomes one plan that
upwell's adapter builds (aquifer#14). An application that wants no profiles composes a plan
without them and pays nothing for them: no variable lookup, no sibling probing, no code.

Three issues define this loading model and depend on each other, so they are designed together:

- **#2** makes the format identifier open, and lets each source carry its parser.
- **#3** introduces sources, layers and plans, and removes the `F: Format` type parameter.
- **#4** provides `Files` and `ProfilePlan` as optional plans on top of #3.

## Goals

- The upwell adapter (aquifer#14) reproduces today's behaviour exactly, from public pieces
  only: `application`, `application-<profile>`, `UPWELL_PROFILES` and `--config`. The one
  deliberate exception, the validation of profile names, is described in
  [Profile names](#profile-names).
- `ConfigManager` has no type parameter. No plan, source or format type leaks into
  `ConfigManager`, `Reloader`, `Live<T>` or upwell's `Cfg<T>` and DI.
- A third-party crate can add a format, a source and a plan without changing aquifer.
- Layer order is precedence, and it is written down once (see [Layers and
  precedence](#layers-and-precedence)).
- A reload runs the plan again with the selection frozen at load, so it reads what a fresh load
  with that selection would read. This keeps the #17/#18 fixes.
- The regression baseline (`tests/baseline/`) passes with no edited row.

## Non-goals

- `FromConfig` / `ConfigReader` (#5). Plans read typed values with serde for now, through
  `Round::get`. That call moves to `FromConfig` when #5 lands.
- Async sources, the fetch phase and `load_async` (#8). This design only keeps the seam open
  (see [Compatibility with related issues](#compatibility-with-related-issues)).
- Secrets and redaction (#9). Origins, watch hints and errors never carry values, so #9 has
  nothing to undo here.
- The front-door builder (#12) and an environment-variable source (`.env("APP_")`). The
  `ConfigManagerBuilder` here is the layer that #12 builds on.
- Writing config back. `Render` is reserved below as a separate trait, and implemented later.
- The file watcher itself. It moves to `aquifer-tokio` in #7 and consumes the watch hints
  defined here.
- Any change to merge semantics, placeholder resolution, defaults seeding or the reloader's
  concurrency model.

## Anti-goals

- **No convention in the core.** The core names no stem, no profile variable and no directory.
  `Files` and `ProfilePlan` take every name from the caller.
- **No globbing.** `dev-*.toml` also matches `dev-eu.toml`. Environment extras come from a
  subdirectory, listed in lexical order, or from an explicit include list.
- **No global registry.** Formats are values in a `Formats` list that the caller builds. There is
  no `inventory` or `linkme`, and no process-wide state.
- **No async in `Plan` or `Source`.** Plans stay synchronous, and the core stays
  runtime-agnostic.
- **No `upwell` name anywhere in aquifer**, including `UPWELL_PROFILES` in signatures, docs or
  errors.

## Constraints

From `AGENTS.md` and the issues:

- Features only add API. A feature never changes an existing signature or behaviour.
- No `upwell-*` dependency, ever.
- Heavy dependencies go to companion crates (`crates/<name>`). Light concepts are additive
  features.
- The core stays synchronous and runtime-agnostic. tokio belongs to `aquifer-tokio` (#7).
- **No new dependency.** This design needs none. Directory listing uses `std::fs::read_dir`,
  and there is no glob crate.
- Error messages never contain resolved values (error-ownership design, rule 2).
- The crate is pre-release (`0.0.0`), so breaking changes are allowed. Each one is listed under
  [Migration](#migration) and goes into `CHANGELOG.md` in the PR that makes it.

## Approaches

Four choices shape everything else. For each one, the options and the recommendation follow.

### 1. Static or dynamic dispatch of plans and sources

- **A. A typestate builder that composes plans statically and erases them once (recommended).**
  `ConfigManager::builder().plan(a).plan(b)` builds a `Chain<Chain<Nothing, A>, B>`. `load()`
  boxes the whole chain once into a `BoxedPlan` stored in the manager. The public `Plan` trait can
  require `Clone`, so a stateful plan is a plain struct. The erasure goes through a crate-private
  object-safe twin trait. For lists assembled at runtime there are `Plans` (a
  `Vec<BoxedPlan>`) and `Sources` (a `Vec<Arc<dyn Source>>`), which is the `Vec<Box<dyn
  Source>>` fallback that #3 asks for.
- **B. Dynamic throughout.** `Vec<Box<dyn Plan>>`, with no generic builder. The types are
  simpler. However, an object-safe `Plan` cannot require `Clone`, so every plan would implement a
  `clone_box` method by hand, or keep its state behind `Arc<Mutex<_>>`. Both leak machinery into
  every third-party plan.
- **C. Tuples.** `impl Plan for (A, B, …)` up to some arity, through a macro. This is static like
  A, but the arity is capped, the documentation gets noisy, and a tuple has nowhere to carry
  resolvers or options.

Runtime cost does not decide between them. A load reads files, and one virtual call or one
`Box` per source is noise next to that. A is recommended for its ergonomics: plans are ordinary
`Clone` structs, composition reads in precedence order, and the type is erased exactly once at
the manager boundary, so nothing reaches `Cfg<T>` or DI.

### 2. When a requested source is read

- **i. Immediately.** `round.layer(source)` reads and merges at once. This is static (no box),
  and the plan sees the value in the same round.
- **ii. Deferred (recommended).** A round only *requests* sources into a `Requests` sink. The
  engine reads them after the round returns, merges them in request order, and shows each
  source's own value to the plan's next round. A request is boxed.

ii keeps `Plan` synchronous while `load_async` (#8) fetches the sources of one round
concurrently. With i, async would need a second, async plan trait. ii also makes the round
boundary explicit: what a round sees is exactly what earlier rounds read.

### 3. How the format type parameter goes away

- **a. Formats become values (recommended).** `Format` is an object-safe trait with `&self`
  methods, implemented by values such as `Toml` and `Yaml`. A source carries its format, and a
  `Formats` list supplies the extension defaults for `Files`. `ConfigManager` loses `F`, and
  `Dynamic` and `into_dynamic` disappear.
- **b. Keep `ConfigManager<F>` as a phantom "default format set".** This keeps
  `ConfigManager::<Toml>::from_str` compiling, but the parameter still leaks into DI, and upwell
  keeps calling `into_dynamic()`. It solves nothing that #3 asks for.
- **c. Move the parameter to `Files<F>`.** The extension set lives in the type. Mixing formats
  then needs type-level lists, and a third-party format still needs a value. This adds
  complexity and gains nothing.

### 4. Where TOML and YAML live

- **α. Additive features in the core, as today, rebuilt on the new `Format` trait (recommended
  for the alpha).** `toml` stays default-on and `yaml` stays off. `format::toml::from_toml` and
  `format::yaml::from_yaml` become crate-private, so no `toml` or `serde_yaml_ng` type is part
  of aquifer's public API. Parser errors are already boxed (`TemplateErrorKind::Syntax`), so a
  major bump of either crate is not a breaking change for aquifer.
- **β. Companion crates now (`aquifer-toml`, `aquifer-yaml`).** This is the strongest isolation,
  and #11 names these crates. The costs are concrete:
  - The core has no default format, so `Config::builder().file("app.toml")` (#12) needs a facade
    crate.
  - A companion crate cannot also be a feature of the core: `aquifer` → `aquifer-toml` →
    `aquifer` is a cycle.
  - The core's unit tests cannot use `aquifer-toml`. A dev-dependency that depends on `aquifer`
    links a second copy of the crate into `#[cfg(test)]` code, so those tests need an in-crate
    test format.
- **γ. Both.** Impossible, because of the same cycle.

α is recommended for the alpha. The openness that #2 asks for comes from the trait, not from
where the two built-in formats live, and α exposes no foreign type. This is **open question 2**.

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

/// A config text format: its identifier, its default file extensions, and its parser.
///
/// Object-safe (`&self` methods, no associated consts), so a source carries it as a value and
/// a format may hold options.
pub trait Format: Send + Sync + 'static {
    /// The format's identifier.
    fn id(&self) -> FormatId;

    /// The file extensions this format claims by default, without the dot. `Files` uses them to
    /// pick files; a source can always name its format explicitly instead.
    fn extensions(&self) -> &[&'static str];

    /// Parses source text into the normalized tree, parsing `${…}` in every string leaf.
    fn parse(&self, text: &str) -> Result<ConfigValue, TemplateError>;
}

#[cfg(feature = "toml")] pub struct Toml;   // id "toml", extensions ["toml"]
#[cfg(feature = "yaml")] pub struct Yaml;   // id "yaml", extensions ["yaml", "yml"]

/// An ordered list of formats: the extension defaults for `Files`, in search order.
#[derive(Clone, Default)]
pub struct Formats { /* Vec<Arc<dyn Format>> */ }

impl Formats {
    /// No formats.
    pub fn new() -> Self;
    /// Every format compiled in, in today's `Dynamic` order: toml, then yaml (`yaml`, `yml`).
    pub fn enabled() -> Self;
    /// Adds `format` last. A format with the same id is replaced in place.
    pub fn with(self, format: impl Format) -> Self;
    /// The format that claims `extension`. When two formats claim it, the later one wins.
    pub fn for_extension(&self, extension: &str) -> Option<&dyn Format>;
    /// `(extension, format)` pairs in search order.
    pub fn extensions(&self) -> impl Iterator<Item = (&'static str, &dyn Format)> + '_;
}

/// Write support, reserved: a later PR adds it as a separate trait so formats without a
/// renderer have no method that only fails.
pub trait Render: Format {
    fn render(&self, value: &ConfigValue) -> Result<String, RenderError>;
}
```

- `FormatId` wraps a `&'static str` (my call). It is `Copy` and needs no allocation, and a
  third-party format declares `const JSON5: FormatId = FormatId::new("json5")`. Nothing persists
  it, so a borrowed static string is enough.
- `parse` takes `&str` (my call). Every realistic config format is text. A binary format can be a
  custom `Source`, which builds its `ConfigValue` itself.
- Third-party formats build trees from the public `ConfigValue` variants and
  `ConfigValue::parsed_str`. Both exist today.
- `Formats::with` replaces a format that has the same id in place (my call). This is how an
  application swaps in its own TOML parser. Rejecting the duplicate instead would make a builder
  method fallible for no gain.
- `Render` lands after the alpha. It needs `ConfigStr` to render its raw template text again,
  with `$$` escaping, which is a separate piece of work.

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
    /// A file; a watcher observes its parent directory, since editors replace files.
    File(PathBuf),
    /// A directory whose listing matters (environment extras).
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

/// A file read with one format.
#[derive(Clone)]
pub struct File { /* origin, format: Arc<dyn Format>, presence */ }

impl File {
    /// A required file parsed with `format`.
    pub fn new(path: impl Into<PathBuf>, format: impl Format) -> Self;
    /// A required file whose format `formats` picks by extension; fails with
    /// `ConfigError::UnsupportedFormat` when there is no extension or no format claims it.
    pub fn by_extension(path: impl Into<PathBuf>, formats: &Formats) -> Result<Self, ConfigError>;
    /// This file, skipped when absent.
    pub fn optional(self) -> Self;
}

/// An in-memory document, parsed at each read (so a reload keeps it).
#[derive(Clone)]
pub struct Memory { /* label, format, text: Arc<str> */ }

impl Memory {
    pub fn new(format: impl Format, text: impl Into<Arc<str>>) -> Self;
    pub fn labelled(self, label: impl Into<Cow<'static, str>>) -> Self;
    /// An already built tree, for embedded defaults and tests.
    pub fn tree(value: ConfigValue) -> Self;
}
```

- The engine owns the required-or-optional policy, and the source only reports which one it is.
  This applies the policy the same way at load and at reload, which is the rationale of #18.
  `File::read` reads directly, and `NotFound` becomes `Ok(None)`, with no exists-check first, as
  `Discovery` does today. A file that disappears between a check and the read is skipped too.
- A required source that is absent fails with `ConfigError::MissingSource { origin }`.
- `File::watch` returns `WatchHint::File(path)` even when the file is absent. A watcher therefore
  sees an optional profile file that is created later.
- `origin` returns `&Origin` (my call): borrowing first, and every source stores its origin
  anyway.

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
pub trait Plan: Clone + Send + Sync + 'static {
    /// Requests this round's sources into `requests` and says whether to continue.
    fn round(&mut self, round: &Round<'_>, requests: &mut Requests) -> Result<Flow, ConfigError>;
}

/// What a plan sees in one round.
pub struct Round<'run> { /* private */ }

impl Round<'_> {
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
pub struct Read { /* origin, value: Option<ConfigValue>, probed: bool */ }

impl Read {
    pub fn origin(&self) -> &Origin;
    /// The source's own tree; `None` when it was optional and absent.
    pub fn value(&self) -> Option<&ConfigValue>;
    /// Whether it was a probe (read, not merged).
    pub fn probed(&self) -> bool;
}

/// The sink a round requests sources into.
pub struct Requests { /* Vec<Request>, Vec<WatchHint> */ }

impl Requests {
    /// Reads `source` after the round and merges it above everything before it.
    pub fn push(&mut self, source: impl Source);
    /// Reads `source` after the round and shows it to the next round, without merging it or
    /// recording it as a source. Used to read include lists (see "Includes").
    pub fn probe(&mut self, source: impl Source);
    /// Watches something the plan itself looked at, such as a listed directory.
    pub fn watch(&mut self, hint: WatchHint);
}
```

The engine, which is crate-private, runs a plan as follows:

1. It starts with an empty table and clones the stored plan.
2. For each round up to `MAX_ROUNDS`, it calls `round` and then reads every request in order.
   - A present pushed source is merged with the existing `merge_into` and recorded as a source.
   - An absent optional source is skipped and logged with `trace`.
   - An absent required source is `MissingSource`.
   - Every request's watch hint is recorded, present or not.
3. When a round returns `Done`, the requests of that round are still read, then the run ends.
4. A plan that is still at `Continue` after `MAX_ROUNDS` fails with `ConfigError::RoundLimit {
   limit }`.

The run returns the tree, the origins of the merged sources in merge order, the deduplicated
watch hints, and the plan's final state.

- `MAX_ROUNDS = 64` (my call), a constant like `MAX_RESOLUTION_DEPTH`. Every built-in plan uses
  at most 3 + the include depth (4) rounds. The cap exists so that a buggy third-party plan fails
  instead of spinning.
- **Cycle detection lives where a plan can actually loop on data: include chains** (my call; see
  [Includes](#includes)). A general "same origin requested twice" check would be wrong. The
  baseline pins that a repeated profile (`dev, eu, dev`) merges `application-dev` again at its
  later position, and an include diamond is legitimate for the same reason. The engine's own
  guarantee is termination through `MAX_ROUNDS`. This narrows the wording of #3 deliberately.
- `Round::get` uses serde today, and its bound becomes `FromConfig` with #5.

Composition and fallbacks:

```rust
/// No rounds. The start of every builder chain, and what `ConfigManager::empty` runs.
#[derive(Clone, Copy, Default)]
pub struct Nothing;

/// Runs `A` to completion, then `B`. `B` sees everything `A` merged; its `previous` starts empty.
#[derive(Clone)]
pub struct Chain<A, B> { /* … */ }

/// One source as a one-round plan.
#[derive(Clone)]
pub struct Single<S>(pub S);

/// Sources chosen at runtime, all requested in one round (the `Vec<Box<dyn Source>>` fallback).
#[derive(Clone, Default)]
pub struct Sources(pub Vec<Arc<dyn Source>>);

/// A type-erased plan. What `ConfigManager` stores; also lets runtime code build lists.
#[derive(Clone)]
pub struct BoxedPlan { /* Box<dyn ErasedPlan> */ }

impl BoxedPlan {
    pub fn new(plan: impl Plan) -> Self;
}

/// Plans chosen at runtime, run in order.
#[derive(Clone, Default)]
pub struct Plans(pub Vec<BoxedPlan>);

// all implement `Plan`
```

`ErasedPlan` is crate-private, with `round` and `clone_box` and a blanket impl for every
`P: Plan`. It is the only `dyn` at the plan level. `Plan` is not object-safe, because it
requires `Clone`, so third-party code never writes a `clone_box`.

### Layers and precedence

A **layer** is one source that was read and merged. The order of layers is the precedence order.
A later layer deep-merges over every earlier one: tables merge key by key, and a scalar or array
replaces whatever is below it. This is the existing `merge_into`, and its behaviour does not
change. Layers are ordered as follows:

1. Chained plans run in builder order (`.plan(a).plan(b)`: `b` wins).
2. Within a plan, rounds run in order.
3. Within a round, sources are read in request order.
4. A probed source is never a layer.

Two more inputs sit outside the plan, as they do today:

- A staged `ConfigOverlay` merges above every layer.
- Bound defaults (`with_config`) fill only the leaves that are still missing, below every layer.

This list goes into the `ConfigManager` docs and the README in PR 3.

### The manager boundary

```rust
/// The merged configuration tree. No type parameter: the plan is erased at `load`.
pub struct ConfigManager {
    root: ConfigValue,
    resolvers: ResolverChain,
    plan: BoxedPlan,            // the load run's final state: what a reload runs again
    sources: Vec<Origin>,       // merged layers, in merge order
    watch: Vec<WatchHint>,
    bindings: Vec<ConfigBinding>,
    triggers: ReloadTriggers,   // until #7 moves the triggers
}

impl ConfigManager {
    pub fn builder() -> ConfigManagerBuilder<Nothing>;
    /// `builder().plan(plan).load()` with the default (environment) resolver chain.
    pub fn load(plan: impl Plan) -> Result<Self, ConfigError>;
    /// One in-memory document (today's `ConfigManager::<Toml>::from_str`).
    pub fn parse(format: impl Format, text: &str) -> Result<Self, ConfigError>;
    /// No layers; environment placeholder resolution only.
    pub fn empty() -> Self;

    pub fn sources(&self) -> &[Origin];
    pub fn watch_hints(&self) -> &[WatchHint];
    // get, get_config, get_declared, resolve_raw, contains, with_resolvers, with_resolver,
    // with_config, with_declared, register_binding, bindings, with_directories (dirs),
    // reload_on_sighup / watch_config / config_reload_debounce / triggers (until #7):
    // unchanged apart from losing `<F>`.
}

/// Builds a manager from plans composed in precedence order.
pub struct ConfigManagerBuilder<P> { /* plan: P, resolvers: ResolverChain */ }

impl<P: Plan> ConfigManagerBuilder<P> {
    pub fn plan<Q: Plan>(self, plan: Q) -> ConfigManagerBuilder<Chain<P, Q>>;
    pub fn source<S: Source + Clone>(self, source: S) -> ConfigManagerBuilder<Chain<P, Single<S>>>;
    /// The chain used while loading (profile variables) and afterwards (placeholders).
    pub fn resolvers(self, resolvers: ResolverChain) -> Self;
    pub fn resolver(self, resolver: Box<dyn Resolver>) -> Self;
    #[cfg(feature = "dirs")]
    pub fn directories<L: Layout>(self, directories: &Directories<L>) -> Self;
    /// Runs the plan (phase `Load`) and erases it into the manager.
    pub fn load(self) -> Result<ConfigManager, ConfigError>;
}
```

`parse` replaces `from_str` (my call). The format is now an argument, and a two-argument
`from_str` would read like the `FromStr` method it is not. `Dynamic`, `into_dynamic`, `format()`
and the old `Format::{ID, parsers}` are removed. `Reloader::new` takes a `ConfigManager`.

### Files (#4)

```rust
/// Config files under a directory by stem, or one exact file. A one-round plan.
#[derive(Clone)]
pub struct Files { /* Search { dir, stem } | Exact { path, format: Option<…> }, formats */ }

impl Files {
    /// Every `<dir>/<stem>.<ext>` for each extension of `formats`, in `Formats` order, each
    /// optional. Formats default to `Formats::enabled()`.
    pub fn new(dir: impl Into<PathBuf>, stem: impl Into<Cow<'static, str>>) -> Self;
    /// Exactly `path`, required, with its format picked by extension.
    pub fn exact(path: impl Into<PathBuf>) -> Self;
    /// The formats used for extension defaults (and the search order).
    pub fn formats(self, formats: Formats) -> Self;
    /// For `exact`: parse with `format` whatever the extension.
    pub fn format(self, format: impl Format) -> Self;
}

impl Plan for Files { /* … */ }
```

- `Files::new(dir, "application")` with `Formats::enabled()` is today's `ConfigManager::<Dynamic>`
  directory search: per stem, every extension in parser order, all optional.
- `.formats(Formats::new().with(Toml))` is today's `ConfigManager::<Toml>`.
- `Files::exact` is today's `load_file` base. With an unknown extension, or none at all, it fails
  with `UnsupportedFormat { path }`, and the baseline pins both cases. The extension is only a
  default: `.format(f)` overrides it, as #2 asks.
- `Files::new` defaults to `Formats::enabled()` (my call). This is what upwell uses, and it is
  what "the extension picks the parser" means.

### ProfilePlan (#4)

`ProfilePlan` wraps a base `Files` and adds two independent kinds of selection:

- An **environment**: exactly one name, at most one active. It selects `<name>.<ext>` beside
  the base, plus the extras in the `<name>/` subdirectory.
- **Profiles**: zero or more names, additive. Each one selects the base's `<stem>-<name>.<ext>`
  sibling.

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
    /// A property path read from the base layer only: a string (comma-separated) or an array
    /// of strings, placeholders resolved against the base layer and the resolver chain.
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

/// How a selected name becomes a file stem.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Naming {
    /// `<stem><separator><name>` (profiles: `application-dev`).
    Suffix(&'static str),
    /// `<name>` (environments: `dev`).
    Bare,
    /// Anything else, from `(stem, name)`.
    Custom(fn(&str, &str) -> String),
}

#[derive(Clone)]
pub struct ProfilePlan { /* base, selections, naming, include, reselect, frozen selection */ }

impl ProfilePlan {
    /// The base files alone: with no selection configured it behaves exactly like `base`.
    pub fn new(base: Files) -> Self;
    pub fn profiles(self, select: Select) -> Self;
    pub fn profile_naming(self, naming: Naming) -> Self;          // default Suffix("-")
    /// The environment selectors, highest priority first; the first that yields wins, and it
    /// must yield exactly one name.
    pub fn environment(self, selectors: impl IntoIterator<Item = Selector>) -> Self;
    pub fn environment_naming(self, naming: Naming) -> Self;      // default Bare
    /// Skip the `<dir>/<environment>/` extras (read by default when an environment is set).
    pub fn without_environment_extras(self) -> Self;
    /// Honor `key` (an array of relative paths) in selected files, up to `depth` levels.
    pub fn includes(self, key: impl Into<Cow<'static, str>>, depth: usize) -> Self;
    /// Select again at every reload instead of keeping the load's selection.
    pub fn reselect_on_reload(self) -> Self;
}

impl Plan for ProfilePlan { /* … */ }
```

Rounds:

1. **Round 0** requests the base `Files`. A plan with no selection configured returns `Done`
   here, so it costs exactly what `Files` alone costs.
2. **Round 1** selects, during a load or when `reselect_on_reload` is set. Otherwise it reuses the
   frozen selection. It then requests the following, in this order:
   - the environment file, through the base's formats: optional, or `exact`'s format for an
     exact base;
   - the environment extras, which are every file in `<dir>/<env>/` whose extension a format
     claims, sorted lexically by file name, non-recursive and optional, plus a
     `WatchHint::Dir` for that directory;
   - each profile file, in selection order, optional.

   Without includes, this round returns `Done`.
3. **Includes** (only when configured) add rounds. See [Includes](#includes).

Selection rules:

- The precedence that #4 asks for is `Select::first([Given(cli), Env(var), BaseKey(key)])`, and it
  is the recommended default. `Select::all` exists for today's additive `load_in` semantics.
- `BaseKey` reads **only the base layer**: the values of round 0's own reads, merged on their
  own, not `merged()`. A profile file that sets the key therefore selects nothing. The key stays
  in the tree (my call), since it is ordinary data the application may read.
- An environment selector that yields more than one name fails with
  `InvalidSelection { key, reason: MultipleEnvironments }`.
- A resolver failure on an `Env` selector is `ConfigError::Provider { key }`, exactly as today.
- Precedence of the layers, lowest first: the base files, the environment file, the environment
  extras (lexical order), each profile in selection order. Profiles beat the environment because
  they are the more specific, explicitly stacked choice. Every one of these files except the
  base files is a *selected file*, which matters for includes.

The `dev-*.toml` hazard: extras never come from a pattern beside the environment file. They come
only from the `dev/` subdirectory, or from an explicit include list. This means `dev-eu.toml`
can never be pulled in by `dev`.

#### Profile names

Selected names must match `[A-Za-z0-9_-][A-Za-z0-9_.-]*`. Any other name is rejected with
`InvalidSelection { key, reason: InvalidName { position } }`, and the message names the selector
key and the position, never the name (my call). Today a name such as `../x` builds the path
`application-../x.toml`. This is the one intended difference from today's behaviour that the
upwell adapter inherits, and only a name that contains a path separator, starts with `.`, or is
empty is affected.

#### Includes

`includes("include", 4)` lets every selected file list more files: `include = ["db.toml"]`, with
paths relative to the including file and the format picked by extension. Listed includes are
required (my call), because a listed file that is missing is a mistake, not an option.

**Recommended semantics: an included file sits directly below the file that includes it.** An
include provides shared defaults that the including file overrides. This is **open question 4**,
since Spring's `config.import` does the opposite. The mechanism uses probes:

1. Round 1 *probes* every selected file instead of pushing it.
2. Each next round probes the includes that the previous round's probes listed, until no include
   is new or the depth cap is reached.
3. A final round pushes everything in its final order. For each selected file in selection
   order, it pushes that file's includes depth-first in post-order (an include's own includes
   first), then the file itself.

A diamond (two files including the same file) is merged at each position, like a repeated
profile. An include chain that reaches one of its own ancestors fails with `IncludeCycle {
origin }`. A chain deeper than the cap fails with `IncludeDepth { origin, limit }`. The rounds
used are 1 + 1 + depth + 1, which is 7 at most for the default depth of 4.

A probed file is read twice in one run, once as a probe and once as a layer. If the file changes
between the two reads, the include list and the merged content can disagree until the next
reload, which the watch hint triggers. This is documented. The alternative ("above" semantics)
needs no probe at all.

### Reload

- At load, the engine runs the plan in `Phase::Load`. **The run's final state becomes the stored
  plan.** For `ProfilePlan`, that state holds the frozen selection, so the selection is fixed by
  data, not by a flag on the manager.
- A reload (`ConfigManager::reread`, called by `StagedReload::prepare`) clones the stored plan and
  runs it in `Phase::Reload` with the manager's resolver chain. `ProfilePlan` keeps its selection
  unless `reselect_on_reload` is set.
- Every source is requested again, so a profile file created after the load is read and an
  optional file deleted since is skipped. This is exactly the #17/#18 behaviour, now general to
  every plan. An exact base stays `Required`, so deleting it fails every reload and keeps the
  live value (baseline row).
- A reload never adopts its run's final plan state (my call). The stored plan stays the load's
  plan, so a reload with `reselect_on_reload` does not change what the next reload starts from.
- Concurrent stages each clone the plan, so `Shared.manager` stays immutable. The reloader's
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

impl Reloader {
    pub fn sources(&self) -> Vec<Origin>;        // was Vec<PathBuf>
    pub fn watch_hints(&self) -> Vec<WatchHint>; // new
}
```

- `StagedReload::is_empty` still compares the root and the sources. A new file that changes no
  value still commits as a source change (baseline row). Watch hints follow the requests, and the
  requests only change when a source or a listing changed.
- An in-memory manager now reports `[Origin::Memory("<in-memory>")]` from `sources()` instead
  of `[]`. It has no watch hint, so a watcher ignores it.
- **#7 coordination.** `ReloadTarget::sources() -> Vec<PathBuf>` becomes `watch_hints() ->
  Vec<WatchHint>`, wherever `ReloadTarget` lives when PR 3 lands (in `aquifer-tokio` if #7
  merged first). For a `File` hint the watcher watches the parent directory. For a `Dir` hint it
  watches the directory, or its parent while the directory is absent. Re-arming the watches
  after a commit whose hints changed is a follow-up for `aquifer-tokio`. Today the watched
  directories are fixed at spawn, and that stays correct for every plan except environment
  extras.

## Errors

`ConfigError` keeps its owner (`managed`) and its rules: typed sources, no resolved values, no
upwell names. The changes:

| Variant | Change | Message |
| --- | --- | --- |
| `Io { path, source }` | unchanged: a file exists but cannot be read | unchanged |
| `Parse { origin, source }` | `path: PathBuf` → `origin: Origin` (an in-memory document reports `<in-memory>`, as today) | `failed to parse config source '{origin}': {source}` |
| `UnsupportedFormat { path }` | unchanged: an exact file whose extension no format claims (no longer used for a format with no parser) | unchanged |
| `MissingSource { origin }` | **new**: a required source is absent | `required config source '{origin}' is absent` |
| `Source { origin, source }` | **new**: a custom source failed; the boxed cause follows the `ProviderError` rule (no values) | `failed to read config source '{origin}': {source}` |
| `RoundLimit { limit }` | **new** | `config plan did not finish within {limit} rounds` |
| `InvalidSelection { key, reason }` | **new**: `reason: SelectionError` (`InvalidName { position }`, `MultipleEnvironments`, `NotAList`), `Copy`, `#[non_exhaustive]` | `invalid selection from '{key}': {reason}` |
| `IncludeCycle { origin }` | **new** | `'{origin}' includes itself through its includes` |
| `IncludeDepth { origin, limit }` | **new** | `includes of '{origin}' are nested deeper than {limit}` |
| `Provider { key, source }` | unchanged; its doc says "a load-time key, such as a profile selector" instead of naming `UPWELL_PROFILES` | unchanged |

- The selection and include variants are unconditional (my call), even though only `ProfilePlan`
  produces them. Gating enum variants on a feature is legal, but it makes downstream matches
  feature-dependent for no benefit.
- A required file that is absent becomes `MissingSource`, not `Io { NotFound }`. One rule for
  every kind of source is worth more than keeping that one `Io` case.
- `ReloadError::Load` nests every one of these unchanged. The nesting diagram in the
  error-ownership design gains `ConfigError ──Source──▶ cause`.

## Migration

| Today | After | In aquifer? |
| --- | --- | --- |
| `ConfigManager<F>`, `Dynamic`, `into_dynamic()`, `format()`, `FormatId` enum, `Format::{ID, parsers}` | `ConfigManager`; `Format` values; `FormatId(&'static str)` | removed / replaced |
| `ConfigManager::<Toml>::from_str(text)` | `ConfigManager::parse(Toml, text)` | wrapper kept, renamed |
| `ConfigManager::empty()` | unchanged | kept |
| `load_in(dir, profiles)` | `ProfilePlan::new(Files::new(dir, "application")).profiles(Select::all([Given(profiles), Env("UPWELL_PROFILES")]))` | **removed** (open question 1); upwell's adapter keeps the name |
| `load_in_with_resolvers(dir, profiles, chain)` | the same plan with `builder().resolvers(chain)` | removed (adapter) |
| `load_in_explicit(dir, profiles)` | `ProfilePlan::new(Files::new(dir, "application")).profiles(Select::given(profiles))` | removed (adapter) |
| `load_file(path, profiles)` | `ProfilePlan::new(Files::exact(path)).profiles(Select::given(profiles))` | removed (adapter) |
| `load_from(&dirs, profiles)`, `load_from_with_resolvers` | `builder().directories(&dirs).plan(…Files::new(dirs.config_dir(), …)…)` | removed (they consulted `UPWELL_PROFILES`) |
| `with_resolvers`, `with_resolver`, `with_config`, `with_declared`, `register_binding`, `with_directories`, `get*`, `contains`, triggers | unchanged apart from `<F>` | kept |
| `sources() -> &[PathBuf]`, `Reloader::sources() -> Vec<PathBuf>` | `-> &[Origin]` / `Vec<Origin>`; plus `watch_hints()` | changed |
| `format::toml::{from_str, from_toml}`, `format::yaml::{from_str, from_yaml}` | `Toml.parse(text)`, `Yaml.parse(text)`; the `from_*` normalizers become crate-private | changed |

Every old loader hard-codes the stem `application`. `load_in` also hard-codes `UPWELL_PROFILES`.
Keeping them would keep upwell's convention in aquifer. The recommendation is to remove them and
let the adapter own them (open question 1). The README example becomes:

```rust
let manager = ConfigManager::load(Files::new("config", "app"))?;
```

## The Upwell adapter (aquifer#14)

Upwell loads config on two paths today:

- **The CLI bootstrap.** Upwell picks the path from `--config`, then `UPWELL_CONFIG`, then the
  default, then `Dir<Config>`. It computes the profiles itself: CLI if given, else
  `UPWELL_PROFILES` read from the process environment, else the defaults. It then calls
  `ConfigManager::<Dynamic>::load_in_explicit(dir, profiles)` for a directory, or `load_file(path,
  profiles)` for a file.
- **`finalize_config`.** When no source was supplied, upwell calls `ConfigManager::load_in(dir,
  &[])`: `Dynamic`, with `UPWELL_PROFILES` resolved through the default environment chain.

The adapter keeps every one of those names, implemented in upwell-config over the new public
pieces:

```rust
// upwell-config (the adapter), not aquifer.
use aquifer::{ConfigError, ConfigManager, Files, ProfilePlan, ResolverChain, Select, Selector};

const STEM: &str = "application";
const PROFILES: &str = "UPWELL_PROFILES";

/// Today's `load_in`: `UPWELL_PROFILES` (through the chain) first, then `explicit`.
pub fn load_in_with_resolvers(
    dir: &Path,
    explicit: &[String],
    resolvers: ResolverChain,
) -> Result<ConfigManager, ConfigError> {
    let select = Select::all([Selector::Given(explicit.to_vec()), Selector::Env(PROFILES.into())]);

    ConfigManager::builder()
        .resolvers(resolvers)
        .plan(ProfilePlan::new(Files::new(dir, STEM)).profiles(select))
        .load()
}

/// Today's `load_in_explicit`: the CLI already settled the profiles.
pub fn load_in_explicit(dir: &Path, profiles: &[String]) -> Result<ConfigManager, ConfigError> {
    ConfigManager::load(ProfilePlan::new(Files::new(dir, STEM)).profiles(Select::given(profiles)))
}

/// Today's `load_file` (`--config <file>`): a required base and its `<stem>-<profile>` siblings.
pub fn load_file(path: &Path, profiles: &[String]) -> Result<ConfigManager, ConfigError> {
    ConfigManager::load(ProfilePlan::new(Files::exact(path)).profiles(Select::given(profiles)))
}
```

Why this reproduces today's behaviour:

- `Files::new` defaults to `Formats::enabled()`, which is today's `Dynamic`, in the same parser
  order.
- `Select::all` puts the `UPWELL_PROFILES` names before the explicit ones, so an explicit
  profile wins a clash. Entries are trimmed and empty ones dropped. A resolver failure is
  `ConfigError::Provider { key: "UPWELL_PROFILES" }`.
- The selection is frozen at load, and a reload repeats the file search.
- Upwell's CLI precedence (`effective_profiles`) and its `--config` and `UPWELL_CONFIG` handling
  stay in upwell unchanged.
- Upwell's test sites change mechanically:
  - `ConfigManager::<Toml>::from_str(t)` becomes `ConfigManager::parse(Toml, t)`.
  - `ConfigManager::<Toml>::empty()` becomes `ConfigManager::empty()`.
  - `config_source<F>(ConfigManager<F>)` becomes `config_source(ConfigManager)`, and
    `into_dynamic()` goes away.
- The only behaviour difference is the [profile-name validation](#profile-names).

## The baseline

The baseline keeps every table row. Only `tests/baseline/harness.rs` changes, as its design
intended:

- `load_dir` builds the adapter's plan above, `ProfilePlan` + `Files` + `Select::all([Given,
  Env("UPWELL_PROFILES")])`, with the existing `MapResolver` chain.
  - The harness's `Formats::Toml` maps to `aquifer::Formats::new().with(Toml)`.
  - The harness's `Formats::Dynamic` maps to `aquifer::Formats::enabled()`.
  - The harness enum is renamed (`Searched`) to avoid the name clash.
- `load_exact` and `Reload::open_exact` use `ProfilePlan::new(Files::exact(path))` with
  `Select::given`. `Reload::in_memory` uses `ConfigManager::parse(Toml, text)`.
- `Reload::sources` maps `Origin::path()` to file names.
- `failure` maps `ConfigError::MissingSource` to `Failure::Io`. The two rows that require an
  exact base keep their expected `Failure::Io` (the file is not there; only the variant moved).
- The unit test `from_str_without_a_parser_is_an_unsupported_format` is replaced by "an exact file
  with an empty `Formats` is `UnsupportedFormat`", since `parse` always has a format.

New tests come with the PRs that add the behaviour:

- **Engine.** Round cap; deferred reads and request order; `previous` scoped per plan in a
  `Chain`; `Phase`; absent required versus optional; watch hints for absent files; deduplicated
  hints.
- **Plans.** Dynamic `Sources` and `Plans`.
- **Formats.** A third-party format, defined in the test, read through `Files` and `File::new`.
  `Formats::with` replacing by id.
- **`ProfilePlan`.**
  - Selection: `first` versus `all`; `BaseKey` read only from the base layer; name validation.
  - Reload: frozen selection on reload, and `reselect_on_reload`.
  - Environment: environment and extras in lexical order; `dev-eu.toml` never read by `dev`.
  - Includes: below-semantics order, diamond, cycle, depth.

## Compatibility with related issues

- **#5.** `Round::get` is the only serde-bound call that plans use, and it switches to
  `FromConfig`.
- **#7.** Triggers consume `watch_hints()` instead of `sources()`. `ReloadTriggers` on the manager
  moves with #7, and no type here depends on it.
- **#8.**
  - Requests are read between rounds, so `load_async` can fetch one round's requests
    concurrently while `Plan` stays synchronous.
  - An `AsyncSource` is pushed through a feature-gated `Requests::push_async`. A synchronous
    `load` of a plan that pushed one fails with a typed error, never by blocking.
  - The placeholder fetch phase is independent of sources.
- **#9.** No origin, hint, selection error or log carries a value. Profile names are logged only
  at `debug`, as today.
- **#11.** No companion crate is needed: TOML and YAML stay features, and `profiles` is a feature
  (questions 2 and 3).
- **#12.** `Config::builder().file("app.toml").env("APP_").load()` is a thin layer over
  `ConfigManagerBuilder`: `.file(p)` = `.plan(Files::exact(p))`, and `.env(prefix)` pushes a
  future environment `Source`. Every builder method here is additive.

## Implementation PRs

These are in dependency order. Each one passes `just check`, and from PR 1 on the baseline is
green.

1. **`refactor(sources): run loads through a private plan engine`** (#3 groundwork). It adds the
   crate-private `Source`, `File`, `Memory`, `Plan`, `Round`, `Requests` (with `probe`),
   `Chain`, `Files`, the engine with `MAX_ROUNDS`, and a private profile plan with
   `Given`/`Env` selection. Together they replace `Discovery`. Parsers are still today's `fn`
   pointers, wrapped. There is no public change, and the baseline and its harness are
   untouched.
2. **`feat(format): open FormatId and formats as values`** (#2).
   - Adds the public object-safe `Format`, `FormatId(&'static str)` and `Formats`. `Toml` and
     `Yaml` become format values, and `from_toml`/`from_yaml` become crate-private.
   - For this one PR, `ConfigManager<F>` stays, bounded by a transitional `FormatSet` (for
     `Toml`, `Yaml` and `Dynamic`), so call sites keep compiling.
   - `format()` and the `FormatId` enum go.
   - If the owner prefers fewer PRs, 2 and 3 merge into one.
3. **`feat(sources): public sources, plans and the erased manager`** (#3).
   - Removes `F`, `FormatSet`, `Dynamic` and `into_dynamic`.
   - Publishes `Source`, `Origin`, `Presence`, `WatchHint`, `File`, `Memory`, `Plan`, `Round`,
     `Read`, `Requests`, `Flow`, `Phase`, `Nothing`, `Chain`, `Single`, `Sources`, `Plans`,
     `BoxedPlan`, `Files`, `ConfigManagerBuilder`, `load` and `parse`.
   - The error variants of this design (except the selection and include ones) land here.
   - `State`, `Reloader::sources` and `Reloader::watch_hints` change to origins and hints, and
     `ReloadTarget` moves to watch hints (in `aquifer-tokio` if #7 landed).
   - Precedence docs go into the API docs and the README.
   - `load_in*`, `load_file` and `load_from*` survive as `#[doc(hidden)]` wrappers over the
     private profile plan, so the harness changes everywhere except the profile rows.
4. **`feat(profiles): ProfilePlan with additive profiles`** (#4, part 1).
   - Public `ProfilePlan` (profiles only), `Select`, `Selector`, `Naming`.
   - Frozen selection with `reselect_on_reload`, `BaseKey`, name validation, and
     `InvalidSelection`.
   - The legacy loaders are deleted, and the harness profile rows move to `ProfilePlan`.
   - **After this PR, upwell#14 can start, and the alpha can be cut** (open question 5).
5. **`feat(profiles): environments and extras`** (#4, part 2). Adds `environment`,
   `environment_naming`, `without_environment_extras` (lexical `read_dir`, `WatchHint::Dir`) and
   `MultipleEnvironments`.
6. **`feat(profiles): includes`** (#4, part 3). Adds `includes(key, depth)` with the semantics
   chosen in open question 4, plus `IncludeCycle` and `IncludeDepth`.
7. Later, not in the alpha: **`feat(format): Render`** (#2 write support).

## Open questions for the owner

1. **Do the legacy loaders, and the `UPWELL_PROFILES` name, leave aquifer?**
   - *Remove them (recommended).* `load_in*`, `load_in_explicit`, `load_file` and `load_from*`
     hard-code the stem `application`, and `load_in`/`load_from` hard-code `UPWELL_PROFILES`.
     Upwell's adapter keeps those exact names over `ProfilePlan` (sketch above). Aquifer then
     names no convention, and the only user of these functions is upwell.
   - *Keep them as convenience wrappers with the convention.* This keeps aquifer's README example
     short, but leaves upwell's names in aquifer's API and docs. That contradicts "aquifer never
     names upwell" and forces aquifer to keep their semantics stable for the adapter's sake.
   - *Keep generic replacements* (`ConfigManager::load_dir(dir, stem)` with no profiles). This is
     harmless, but it is #12's front door under another name. Better to design it there.
2. **TOML and YAML: features in the core for the alpha, or companion crates now?**
   - *Features (recommended).* This is the smallest change. `toml` stays default-on. No foreign
     type stays in the public API (the `from_*` normalizers become private), so semver isolation
     is already achieved.
   - *`aquifer-toml` and `aquifer-yaml` now*, as #11 lists them. This is the strongest isolation.
     The cost: there is no default format in the core, the front door (#12) needs a facade crate,
     and the core's unit tests need an in-crate test format, because a dev-dependency on a crate
     that depends on `aquifer` duplicates the crate in `#[cfg(test)]` code. Moving later is a
     breaking change either way, so the decision is cheapest now.
3. **Where does `ProfilePlan` live: a `profiles` feature, or the `aquifer-profiles` crate that #11
   lists?**
   - *A `profiles` feature, default off (recommended).* It has no dependency: no glob, only
     `read_dir`. `AGENTS.md` puts light concepts in features. Default-off makes "apps that want
     no profiles pay nothing" true at compile time too, and upwell enables it.
   - *Default on.* This is friendlier for newcomers, but compiles code most apps do not use.
   - *A companion crate.* This makes sense only if profiles later gain a heavy dependency.
     `ProfilePlan` uses only public API (`Plan`, `Files`, `Round::get`), so it can move later
     without core changes.
4. **Where does an included file sit in precedence?**
   - *Directly below the file that includes it (recommended).* An include is shared defaults,
     which the including file overrides. This matches C includes, HOCON and Compose `extends`,
     and it is what someone writing `include = ["common.toml"]` in `dev.toml` expects. The cost
     is probe reads: each selected file is read twice per run, with a documented, self-healing
     race.
   - *Directly above it,* as Spring's `config.import` does: the imported file overrides the
     importer. No probes are needed, so the implementation is simpler, but values in `dev.toml`
     lose to its own includes.
   - Either way, includes come only from selected files, they are required, they are capped in
     depth, and they are checked for cycles.
5. **What does the alpha contain?**
   - *Cut after PR 4 (recommended).* `Files`, sources, plans, open formats and additive profiles
     are everything upwell#14 needs. Environments (PR 5) and includes (PR 6) follow on the same
     release branch without blocking upwell.
   - *Wait for PRs 5 and 6* so that #4 closes in one release. That delays upwell#14 by work it
     does not use.
