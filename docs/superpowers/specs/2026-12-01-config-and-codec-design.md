# Config and Codec: binding without serde lock-in (aquifer#5)

## Why

Every typed read in aquifer requires `T: DeserializeOwned`. The bound sits on
`ConfigProperties`, `get`, `bind`, `Round::get` and `condition`. And `de.rs`, a 640-line serde
`Deserializer`, is the only way a config subtree becomes a Rust value. So binding is locked to
serde:

- A type that can't or shouldn't implement `Deserialize` can't be read at all.
- While a value is read, it can't use what aquifer knows (placeholders, paths, budgets),
  except through serde's visitor protocol.

This should be fixed before upwell adopts aquifer (#14). After that, the bound would be
load-bearing in two code bases.

#5 makes serde one way to read a value instead of the only way. Nothing changes for a type
that keeps using serde.

## Goals

- **A core read API that doesn't name serde:** the `Codec` trait over a `ConfigReader`.
- **Every serde type keeps working.**
  - A `#[derive(Config)]` type needs no change.
  - A foreign serde type is read through `Serde<T>`.
  - Common std types have their own built-in impls.
- **Opt-in blanket support.** With `serde-blanket` on, every `Deserialize` type is a `Codec`.
- **The same resolution semantics as today:**
  - the budgets: resolution depth 64, 4,096 lookups, 1 MiB of rendered output;
  - cycle detection;
  - the coercion rules;
  - the error paths.

## Non-goals

- **A native, field-by-field derive.** In #5 the derive delegates to serde (owner decision). A
  native derive is the next issue, after #5 and before #8 (owner decision).
- **Removing serde as a dependency.** Every format parses through serde: `toml::from_str`, the
  serde-based `Raw` tree for JSON, JSON5 and RON, and `serde_yaml_ng`. The `serde` feature
  gates the binding bridge, not the crate.
- **Encoding.** `Codec` decodes only (owner decision). `encode` can come later as a provided
  method that returns "unsupported" by default, so adding it won't break anyone.
- **Any change to how providers resolve placeholders.** That is #8.

## Anti-goals

- **Changed behaviour for an existing serde type.** A type that deserialized before reads the
  same way after: the same coercions, errors and defaults.
- **Runtime erasure where a static choice exists.** The resolver set reaches `Codec` as a type
  parameter, not as a `dyn`.
- **Deprecation shims.** Aquifer is unreleased (`0.0.0`, no tags) and upwell hasn't adopted it,
  so renames are clean breaks (owner decision).

## Approaches considered

1. **A blanket impl behind a default-on `serde` feature** (the issue's sketch). Every
   `Deserialize` type is readable with no change. Cargo unifies features, so one crate turning
   `serde` on breaks another crate's hand-written `Codec` for any type that also derives
   `Deserialize`. It also rules out native impls for std types. *Rejected as the default.*
2. **Only an opt-in bridge.** Serde types opt in per type; the derive does it for you, and
   `Serde<T>` covers foreign types. Features stay additive and migration is small. *Kept as the
   default.*
3. **Both, the owner's pick.** The opt-in bridge by default, plus `serde-blanket`, off by
   default, for users who accept its cost (see below).

## Design

### Two traits

`Config` is what the derive implements: the type-level binding. **`ConfigProperties` is renamed
`Config`, with no alias** (owner decision). `#[derive(Config)]` then implements the trait
`Config`, the way `#[derive(Deserialize)]` implements `Deserialize`. The trait and the derive
live in different namespaces, so they share the name. `ConfigPath: Config` is otherwise
unchanged.

```rust
pub trait Config: Codec + Send + Sync + 'static {
    const NAME: &'static str;
    const DEFAULTS: DefaultSpec = DefaultSpec::none();
    const SCHEMA: ConfigSchema = ConfigSchema::UNDECLARED;
    /// The value shape when `SCHEMA` is undeclared. `ValueSchema::Any` by default; the derive
    /// and `codec_via_serde!` fill it by tracing `Deserialize`.
    fn undeclared_schema() -> ValueSchema { ValueSchema::Any }
}
```

`ConfigBinding::of` reads `T::undeclared_schema` where it calls `trace::<T>()` today. A
hand-written `Config` with neither a declared schema nor serde reports `Any`. Its author can
return `aquifer::schema::trace::<Self>()` (feature `serde`) to keep today's traced shape.

`Codec` reads one value out of the tree. Every typed read goes through it.

```rust
pub trait Codec: Sized {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError>;

    /// The value for a field that is absent from the tree. An error by default
    /// (`TemplateErrorKind::Missing` at `path`); `Option<T>` returns `None`.
    fn absent<R: Resolve>(path: &str) -> Result<Self, TemplateError> { … }
}
```

- **The resolver set is a type parameter of the method, not of the trait.** #5 adds a small
  `Resolve` trait: `resolve(&self, key) -> Result<Option<Cow<str>>, ProviderError>`.
  `ResolverChain` implements it, and `ResolveCtx` becomes generic over it.
- **#8 then replaces `ResolverChain`** with static resolver sets that implement `Resolve`. Every
  `Codec` impl, hand-written or derived, compiles across #8 unchanged. #8 designs `Resolve`
  properly; #5 gives it only what `ResolveCtx` needs today.
- **`ResolveCtx` and `ValueDeserializer` are public, so their signatures change.** That is
  acceptable: there are no shims (see *Anti-goals*).

### `ConfigReader`

`ConfigReader<'cfg, 'ctx, R>` is a cursor over one node. It holds:

- the node;
- `&mut ResolveCtx<'cfg, R>`, which carries the budgets, the root (for property paths), the
  resolvers and the dependency record;
- the node's path, used in errors.

It has the semantics of today's `ValueDeserializer`, which it replaces as the core.

**Scalars:**

- `str() -> Result<String>`: the rendered string. Templated text is allowed.
- `bool()`.
- `int::<T: TryFrom<i128>>()`: narrowed, with `OutOfRange` as today.
- `float() -> f64`.
- A full `${…}` placeholder takes the type the accessor asks for. A templated leaf can only be
  read with `str()` (`PartialInNonString`).

**Structure:**

- `kind() -> NodeKind` (`Null`, `Bool`, `Int`, `Float`, `Str`, `Seq`, `Map`) and `is_null()`.
  Neither resolves anything.
- `seq() -> SeqReader` and `map() -> MapReader`. Each child reader borrows the shared
  `&mut ResolveCtx`, so these are lending cursors with an inherent `next(&mut self)`, not
  `Iterator`s. A `while let Some(child) = seq.next()` loop replaces `for`.
- `field(name) -> Option<ConfigReader>`.
- `get::<T: Codec>(name) -> Result<T>`. When the field is absent it returns `T::absent(path)`,
  so a missing `Option` field reads as `None` and any other type errors, as with serde.

**Errors:**

- `path() -> &str`.
- `error(kind) -> TemplateError`, stamped with the path.
- `mismatch(expected)`.

**The serde bridge** (feature `serde`): `serde::<T: DeserializeOwned>() -> Result<T>`. It runs
today's `ValueDeserializer` over the same node and the same `ResolveCtx`. So the budgets and
the dependency record are shared across the codec and serde halves of one read.

### Built-in `Codec` impls

These decode with today's serde coercions, and a table test asserts that they agree with the
serde path.

**Native** (cfg'd out under `serde-blanket`, except `ConfigValue`):

- `bool`, `char`;
- `i8`–`i128`, `isize`, `u8`–`u128`, `usize`;
- `f32`, `f64`;
- `String`, `Box<str>`, `PathBuf`;
- `Option<T>`, `Box<T>`;
- `Vec<T>`, `VecDeque<T>`, `BTreeSet<T>`, `HashSet<T, S>`;
- `BTreeMap<String, T>`, `HashMap<String, T, S>`;
- tuples up to 6;
- `Secret<T>`;
- `ConfigValue`, the raw, unresolved subtree. It has no `Deserialize` impl, so its native impl
  stays under the blanket. That is coherent: the blanket only covers `Deserialize` types.

**Implemented inside aquifer through serde** (feature `serde`), for std types with no single
obvious native shape:

- `Duration`;
- `IpAddr`, `Ipv4Addr`, `Ipv6Addr`;
- `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`.

They read exactly as they do today.

### The serde bridge (feature `serde`, on by default; `derive` implies it)

- **`Serde<T>(pub T)`**: `impl<T: DeserializeOwned> Codec for Serde<T>`, which coherence
  allows. This is the route for foreign types, at the top level and inside hand-written
  codecs: `manager.get::<Serde<url::Url>>("x")?.0`. A downstream crate can't implement
  `Codec` for a foreign type, because of the orphan rule.
- **`aquifer::codec_via_serde!(Type, …)`**: implements `Codec` (and, for `Config` types, fills
  `undeclared_schema` with tracing) for the caller's own types, by delegating to
  `reader.serde()`.
- **`#[derive(Config)]`** emits `impl Codec for T { fn decode(r) { r.serde() } }`, plus
  `undeclared_schema` via tracing, alongside the `Config` impl. Derived types need no change.
  - **`#[config(codec = manual)]`** makes the derive skip the `Codec` impl and keep the schema
    and defaults. The author writes `Codec`. This is the escape hatch for a type whose fields
    serde can't read (owner decision).
- **`ViaSerde`**, the schema probe level that traces `Deserialize`, moves behind this feature.
  Without it, `Probe` falls back to `ViaOpaque`.

### The blanket bridge (feature `serde-blanket`, off by default; implies `serde`)

**This is the one documented exception to AGENTS.md's "Features only add API" rule** (owner
decision).

- `impl<T: DeserializeOwned> Codec for T { r.serde() }`.
- The native impls are `#[cfg(not(feature = "serde-blanket"))]`, except `ConfigValue`'s. Std
  types then read through serde, which behaves the same way because of the agreement table.
- `#[derive(Config)]` must then not emit `Codec`. A proc macro can't see aquifer's features,
  so `aquifer` forwards the feature (`serde-blanket = ["serde",
  "aquifer-macros?/serde-blanket"]`) and the macro branches on `cfg!(feature =
  "serde-blanket")`. Feature unification keeps the two crates in step. `#[config(codec =
  manual)]` is a compile error under the blanket.
- **The documented cost**, anywhere in a build where any crate enables the feature:
  - a type that derives `Deserialize` can't also have a custom `Codec`;
  - a `Codec`-only type can't sit inside `Vec`, `Option`, a map or `Secret`, because those
    impls now come from serde.

  A `Codec`-only type can still be read at the top level, and coherence still allows
  hand-written impls for local types.
- **The gates:**
  - `cargo lint`, `just test`, `just doc` and `test-doc` switch from `--all-features` to an
    explicit feature list without `serde-blanket`.
  - CI adds a separate blanket job: build, clippy and the tests that make sense there.
  - docs.rs metadata uses the same explicit list.

### Read APIs

Every `T: DeserializeOwned` read bound becomes `T: Codec`:

- `ConfigManager::get` and `get_in`;
- `ResolvedConfig::deserialize`, renamed `decode`;
- `StagedReload::get`, `Reloader::get` and `Round::get`;
- `condition`'s `deserialize`, renamed `decode`;
- the free functions `from_value` and `from_value_in`, renamed `decode` and `decode_in`.

The binding and reload paths (`bind`, `get_config`, `TypedBinding`, `config_with_snapshot`,
`ConfigBinding::of`) take `T: Config`. None of the old names stays.

### Unchanged

- `DefaultSpec` and `EnumTag`: defaults are seeded into the tree before decoding.
- The schema constants.
- Fingerprinting.
- The error types: `TemplateError`, with a path.

## Delivery: a stack of three PRs, each under about 1,000 production lines

1. **`ConfigReader`, `Codec` (with `absent`), `Resolve` and the built-in impls.**
   - `ResolveCtx` becomes generic over `Resolve`.
   - `ValueDeserializer` is rebuilt on the reader's state.
   - The agreement table, native against serde.
   - This design doc.
2. **The switch.**
   - `ConfigProperties` becomes `Config` (with `undeclared_schema`).
   - The read APIs take `Codec` or `Config`, with the renames above.
   - The derive emits `Codec` and supports `#[config(codec = manual)]`.
   - `Serde<T>` and `codec_via_serde!`.
   - The `serde` feature gates the bridge and `ViaSerde`, and `derive` implies `serde`.
   - Migration notes in the PR body. The changelog is generated.
3. **`serde-blanket`.**
   - The blanket impl and the cfg'd-out native impls.
   - The macro feature forwarding.
   - The gates and CI switch to explicit feature lists, plus the blanket job and docs.rs
     metadata.
   - The README feature table and docs, including the documented exception.

## Left to the builder

- The internal module layout (`src/codec/…`), and whether `de.rs` moves under `codec/serde.rs`.
- The concrete reader cursor types, and whether `MapReader` yields owned or borrowed keys.
- How the agreement table is generated: a macro, or a table of cases.

## Calls made without the owner (review while reading)

- **`Serde<T>`** as the route for foreign types (orphan rule). `codec_via_serde!` is only for
  your own types.
- **`Codec::absent`** as the hook for missing fields, so that `Option<T>` reads `None`.
- **`Config::undeclared_schema`** (default `Any`) replaces the implicit trace. A hand-written
  `Config` loses its traced schema unless it opts in.
- **`Duration` and the `net` address types are bridged through serde inside aquifer**, rather
  than given a native format. A native shape (such as `"30s"`) would change behaviour.
- **`seq()` and `map()` are lending cursors**, not `Iterator`s (a borrow-checker constraint).
