# Embedded defaults: one base config file, compiled in

## Why

Field defaults (`#[default = ".."]`, `Config::DEFAULTS`) belong to a **type**, but config is
bound per **path**. Two bindings of one type (`Db` at `db.primary` and at `db.replica`) can't
have different defaults. A library's field defaults are also the only defaults its users get:
the application can't restate the base state in one place. The owner wants:

- **One base file the application owns**, embedded in the binary, that is the single source
  of truth for the base state. It sets defaults per path and overrides any library's field
  defaults.
- **Field defaults stay as the last fallback.** They are a good starting point, and a library
  that adds a field must not break apps whose file doesn't mention it.
- **The file is optional**, and when present **every other source overrides it**.
- **Compile-time errors** for a broken file, and a structure where the value tree and format
  parsing can be used without the rest of aquifer (owner's reason for picking approach 2a).

## Today

- `seed_defaults_into` (`src/managed/source/tree.rs`) fills each binding's `T::DEFAULTS` into
  the merged tree at the binding's path, **only where no layer set a key**.
  `filled_root` (`src/managed/snapshot.rs`) does the same for a single read.
- So a runtime file at the bottom already beats field defaults:
  `.source(Memory::new(Toml, include_str!("defaults.toml")).labelled("defaults"))`. But:
  - nothing checks it against the bound types, so `db.primary.prot = 1` is silently unused;
  - it is an ordinary source, so nothing keeps it at the bottom or makes it the base;
  - it is parsed again at every load and reload.

## Goals

- `aquifer::defaults!("defaults.toml")` reads, parses and checks the file at compile time.
  A syntax error is a compile error that points at the file's line and column. A malformed
  `${…}` is a compile error naming the file and the dotted key. Placeholders are parsed after
  the format library builds its tree, so no parser offers a line for them.
- The tree is embedded as static data. Loading never parses it.
- `ConfigManagerBuilder::defaults(…)` holds it in a dedicated base slot, under every plan and
  source regardless of call order, and above field defaults.
- When a type is bound at a path, the base tree under that path is checked against the
  type's declared schema. A key that is not a field (or a field alias) is an error naming the
  path, the key and the type.
- Custom formats use the same slot. They are parsed once, when the manager is built, because a
  proc macro can't run a format defined in the user's crate.
- A new crate, `aquifer-value`, holds the value tree, the template parser and the built-in
  formats' parsing. Both `aquifer` and `aquifer-macros` depend on it, so the macro parses with
  exactly the code that parses files at runtime.

## Non-goals

- Several base files (one per library) layered together. The application owns the one base.
  A library that wants to share a default file ships it for the application to merge into its
  own, or keeps using field defaults.
- Checking value **types** against the schema. A wrong type surfaces at the typed read, as
  today.
- Per-value provenance (which layer set each key). It is a separate idea ("where did this
  value come from"), and it's on the roadmap list.
- Default functions and post-load hooks (`#[config(default = fn)]`, `finish`). They're a
  separate design.
- The native field-by-field derive. It's a separate issue, after #5.

## Anti-goals

- **Two parsers that can disagree.** The macro must never re-implement a format's
  normalization. That's the reason for the shared crate.
- **Field defaults becoming dead.** They keep filling whatever the base file leaves out.
- **Behaviour changes for apps that don't use it.** With no `.defaults(…)`, loading is
  unchanged.
- **Making secrets easy to embed.** The docs must say that the file is compiled into the
  binary in plain text.

## Approaches considered

1. **A runtime base slot only** (`include_str!`, parsed once at build). This is cheap and
   needs no new crate, but errors only show up at startup. *Kept only as the route for custom
   formats.*
2. **A compile-time macro.**
   - **2a, the owner's pick:** split the value tree, the templates and format parsing into
     `aquifer-value`, so the macro runs the real parser and emits a static tree.
   - **2b:** the macro checks syntax with the format crates directly and embeds the text, and
     aquifer parses it at startup. 2b was rejected: it duplicates parsing (two parsers that
     can disagree), errors on placeholders and normalization come late, and it gives no
     reusable value crate.
3. **A build script that generates the code.** Worse ergonomics than 2 in every way. Dropped.

## Design

### The `aquifer-value` crate (`crates/aquifer-value`)

It holds everything needed to turn text into a tree:

- `ConfigValue` and `ConfigStr`, with their placeholder segments (`src/value*`);
- the `${…}` template parser (`src/parse.rs`);
- the `Format` trait, `FormatId`, `SyntaxError` and `Location`;
- each built-in format's type (`Toml`, `Json`, `Json5`, `Yaml`, `Ron`, `SonicJson`) and its
  `parse`, plus the shared tree conversion (`src/format/tree.rs`);
- a parse error type, `ParseError`, with the parse-time kinds: unterminated or malformed
  placeholder (carrying the dotted key path of its leaf), and `Syntax(SyntaxError)`.

**Format features live on `aquifer-value`.** `aquifer`'s features forward to it, and to the
macro crate when present, for example
`toml = ["aquifer-value/toml", "aquifer-macros?/toml"]`, so one switch turns a format on
everywhere. The format libraries move with it. None is new.

**What stays in `aquifer`:** `Render`, `Edit`, `FormatSet` and the editors. `impl Render for
Toml` is a local trait on a foreign type, which coherence allows. Resolution, codecs, sources,
the manager, the reloader and write-back stay too.

**Public paths don't change.** `aquifer` re-exports everything at its current paths
(`aquifer::ConfigValue`, `aquifer::format::Toml`, …).

**`Format::parse` returns `ParseError`** instead of `TemplateError`, and
`TemplateError: From<ParseError>` keeps every caller's `?` working. A custom `Format`
implementation changes one return type. No shim is needed, since aquifer is unreleased. The
reason: `TemplateError` also carries resolution errors (`ProviderError`, budgets), which
belong to aquifer, not to parsing.

### The static tree

`ConfigValue` owns its `String`s and `Vec`s, so it can't be a `const` or `static` built at
compile time. `aquifer-value` adds a borrowed mirror:

```rust
pub enum StaticValue {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    /// The string's source text; its placeholders were checked by the macro.
    Str(&'static str),
    Array(&'static [StaticValue]),
    Table(&'static [(&'static str, StaticValue)]),
}

impl StaticValue {
    pub fn to_value(&self) -> ConfigValue { … }
}
```

`to_value` re-parses each string's placeholders. That can't fail, because the macro already
parsed them, and it is a single cheap walk done once per manager build. Storing pre-parsed
segments instead is the builder's call (see *Left to the builder*).

### The macro: `aquifer::defaults!`

```rust
static DEFAULTS: aquifer::Defaults = aquifer::defaults!("config/defaults.toml");
```

- The path is relative to `CARGO_MANIFEST_DIR`, like `include_str!` in a crate root.
- The format is picked by file extension, from the formats compiled in. An optional
  `format = Json5` argument overrides it. An unknown extension, or a format whose feature is
  off, is a compile error naming the features that would enable it.
- The macro parses the file with `aquifer-value`'s `Format::parse`. A `ParseError` becomes a
  `compile_error!` spanned on the path literal. A syntax error carries the file, line and
  column from `SyntaxError`, and a placeholder error carries the file and the dotted key.
  Like every `SyntaxError`, it never quotes the text.
- The output is a `Defaults` value wrapping a `&'static StaticValue`, labelled with the file
  name for errors and origins. The macro also emits `include_bytes!` of the absolute path, so
  editing the file rebuilds the crate.
- **The feature:** a new `embed` feature enables `aquifer-macros` and the macro. `derive` and
  `embed` both pull in the macro crate, independently.

### The base slot

```rust
ConfigManager::builder()
    .defaults(&DEFAULTS)                       // compile-time, built-in format
    .file("app.toml")
    .env("APP_")
    .load()?;

ConfigManager::builder()
    .defaults(Defaults::parse::<MyFormat>("defaults.my", include_str!("defaults.my"))?)
    …
```

- `defaults(impl Into<Defaults>)` sets the one base slot. Calling it again replaces it.
  `Defaults::parse::<F: Format>(label, text)` is the runtime route for custom formats. It
  parses once, and its error is a `ConfigError` the caller sees before `load`.
- **The order, bottom to top:** field defaults, then the base slot, then every plan and source
  in call order. `seed_defaults_into` then fills only what is still missing, which is today's
  fill rule, unchanged.
- **The base is a source like any other (owner decision).** It is the engine's first layer,
  so plans see it while they run: `Round::merged()` includes it. A base file can therefore set
  keys that steer loading, such as a default profile selection or an include. Every later
  layer still overrides it. This is unlike field defaults, which are filled in after the
  engine has finished and which plans never see. The work belongs in the source engine
  (`src/sources/engine.rs`), as a layer that every run, and every reload, starts from.
- **Reloads** reuse the converted base tree (an `Arc<ConfigValue>`). It's never re-read.
- **Write-back:** the base is never a write target. It isn't a file and never appears among
  `write_targets`.
- **`sources()`** lists the base first, as `Origin::Memory(label)` with the file name as the
  label. It is constant across reloads, so the origin lists a reload compares stay stable.

### The check against bindings

Every typed read meets its type and path in one place: `config_with_snapshot` / `filled_root`
(`src/managed/snapshot.rs`). That covers `get_config`, `bind`, `Reloader::bind`, the
declared reads and every reload. The check runs there, before the field defaults are filled,
and returns a `ConfigError`, which those paths already return. So no signature changes, and an
app without `.defaults(…)` never runs it.

- **What's checked:** the base tree's keys under the binding's path, and only those, never
  user sources. A stray key in a user's `app.toml` behaves exactly as today.
- **Against what:** the type's declared `Struct` shape. A key must be a field's `name` or one
  of its serde aliases. The check recurses into fields whose own type declares a schema. It
  walks through `#[serde(flatten)]` fields, and accepts any key where a flattened map could
  take it. It stops at `Value`, `Enum` and `Undeclared` shapes, which it can't judge.
- **Aliases:** today the derive drops `#[serde(alias)]`. PR 2 records aliases in a new
  `FieldSchema::aliases: &'static [&'static str]`, so a valid alias in the base file isn't
  rejected.
- **The error:** an extra key is `ConfigErrorKind::UnknownDefault { path, key, type_name }`.
  It is reported at the first typed read of that binding, which in practice is startup.
- **Keys under paths no binding covers** are allowed, because the app may read them with
  `get`.

## Delivery: a stack, each PR building and passing the gates alone

1. **`aquifer-value`: a pure move.** Create the crate, move the value tree, the templates,
   `Format`, `FormatId`, `SyntaxError` and the built-in parsers, add `ParseError`, forward the
   features, and re-export at today's paths. Behaviour doesn't change. It may run over 1,000
   lines because it's a move, so the PR body counts moved lines separately from new ones.
2. **`StaticValue`, `Defaults`, the base slot and the binding check**, with
   `Defaults::parse` for any format. This works without the macro.
3. **The `defaults!` macro and the `embed` feature**, with trybuild cases for syntax errors,
   unknown extensions, missing features and a missing file.

**Follow-up issue, not in this stack: checking the schema at compile time.**
`defaults!("defaults.toml", db.primary: Db)` could emit a `const` assertion that walks
`Db::SCHEMA`. On stable, a const panic can't format the key into its message, so the error
would be generic. Whether that is worth it, next to the load-time check, is for later.

## Constraints

- AGENTS.md: companion crates live in `crates/<name>`, there are no `upwell-*` dependencies,
  and features only add API.
- MSRV 1.91. Every published crate packages (`just package`). The new crate needs its
  crates.io name checked and reserved, which belongs with #15's name checks.
- No new third-party dependencies. The format libraries move into `aquifer-value`, and the
  macro crate gains a dependency on `aquifer-value` only.
- The proc macro compiles the format parsers for the host too. That is a build-time cost
  only, and only with `embed`.

## Left to the builder

- `aquifer-value`'s module layout, and whether `tree.rs`'s helpers are public or
  `#[doc(hidden)]`.
- `StaticValue::Str` as source text or as pre-parsed static segments.
- How `Defaults` stores the converted tree (`OnceLock` or built per manager), and its
  `Debug`.
- The exact `UnknownDefault` message text.

## Calls made without the owner (review while reading)

- The crate is named **`aquifer-value`**.
- **`Format::parse` returns `ParseError`** (a one-type change for custom formats), rather than
  moving `TemplateError` and `ProviderError` into the value crate.
- **There is one base slot.** A second `.defaults(…)` replaces the first, and there's no
  library-level stacking.
- **A new `embed` feature** for the macro, independent of `derive`.
- **The binding check is keys-only and runs at the typed read** (`filled_root`), which every
  binding path shares. No API turns fallible. It allows unbound paths and accepts serde
  aliases, which PR 2 records in `FieldSchema`.
- **A placeholder error names the dotted key, not a line.** Line tracking for placeholders
  would mean span tracking in all six parsers.
- **The base appears in `sources()`**, first, as `Origin::Memory(label)`.
- **Value types aren't checked at build.** The typed read reports them.
