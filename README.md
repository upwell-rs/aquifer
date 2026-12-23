# aquifer

Layered, format-agnostic configuration for Rust: a normalized `ConfigValue` tree, a
placeholder grammar (`${KEY}` / `${KEY:default}`) resolved through a `Resolver` chain while
a value is read, and staged, all-or-nothing reload.

> **Status: pre-release.** This crate was split out of
> [`upwell-config`](https://github.com/upwell-rs/upwell/tree/master/crates/config) with its
> full history (`git filter-repo`; upwell commit references in messages are rewritten to
> `upwell-rs/upwell#N`). It has no dependency on upwell; upwell integrates it (aquifer#14).
> The roadmap is tracked in the [issues](https://github.com/upwell-rs/aquifer/issues).

```rust,ignore
use aquifer::{Config, ConfigManager, Files, Reloader};

/// The HTTP server.
#[derive(serde::Deserialize, Config)]
#[config(path = "server")]
struct Server {
    /// Port to listen on.
    #[config(default = "${PORT:8080}")]
    port: u16,
}

let manager = ConfigManager::load(Files::new("config", "app"))?; // config/app.toml, .yaml, ...
let reloader = Reloader::new(manager);
let server = reloader.bind_declared::<Server>()?;

let staged = reloader.stage()?;          // re-read every source, nothing published yet
for change in staged.changed() {
    println!("{} changed", change.path);
}
staged.commit()?;                        // publish atomically; drop `staged` to abort

println!("port {}", server.get().port);
```

## Layout

| Path | Crate |
|---|---|
| `/` (root) | `aquifer`, the configuration core. |
| `crates/aquifer-macros` | `#[derive(Config)]` and `defaults!`, re-exported as `aquifer::Config` and `aquifer::defaults!`. |
| `crates/aquifer-value` | The `ConfigValue` tree, `${…}` templates and the reading of documents into it with [`upwell-format`](https://crates.io/crates/upwell-format)'s formats and sets, re-exported by `aquifer` at its own paths. `defaults!` parses with it at compile time. |
| `crates/*` | Companion crates for heavy dependencies, as they are split out (aquifer#11). Formats and profiles are features of `aquifer` instead. |

The root crate holds two layers. The **parser** is the format-agnostic core: a normalized
`ConfigValue` tree, the placeholder grammar, a `Resolver` chain and `decode`, which reads any
`Codec` out of the tree and resolves placeholders *while* it reads. On top of it, `ConfigManager`
runs a plan from `aquifer::sources` that reads and merges sources (files found by base name,
exact files, in-memory documents, prefixed environment variables, or a `Source` of your
own), and `Reloader` runs that plan
again and publishes changed values into typed `Live<T>` handles: staged, inspectable, and
committed atomically with no locks.

## Layers and precedence

A **layer** is one source that was read and merged. A later layer deep-merges over every
earlier one: tables merge key by key, and a scalar or an array replaces whatever is below it.

```rust,ignore
let manager = ConfigManager::builder()
    .plan(Files::new("/etc/app", "app"))                   // lowest
    .plan(Files::new("config", "app"))
    .source(Memory::new(Toml, overrides).labelled("cli"))  // wins
    .load()?;
```

The usual layout has shorthands: `.file(path)` reads one required file, and `.env("APP_")`
layers the environment variables with that prefix over it, so `APP_SERVER__PORT=8080`
overrides `server.port` (`__` nests, a single `_` stays in the key, names are lowercased, and
values are literal strings):

```rust,ignore
let manager = ConfigManager::builder().file("app.toml").env("APP_").load()?;
```

1. Chained plans run in builder order: with `.plan(a).plan(b)`, `b` wins.
2. Within a plan, rounds run in order.
3. Within a round, sources and layered probes merge in request order.
4. A probe is a layer only when layered.

A staged `ConfigOverlay` merges above every layer, and bound defaults fill only the leaves
still missing, below every layer. From the bottom up, the order is: field defaults, then the
base defaults, then every plan and source in call order, then the overlay.

### Base defaults

An application can own one base config, set with `.defaults(…)`, that states its defaults per
path in one place. It is the first layer of every load and reload, below every plan and source
whatever the call order, and above the field defaults of the bound types, which fill only what
it leaves out. It is listed first in `sources()` and never written back. Under a bound type's
path, a key the type doesn't declare (a misspelled field) is an `UnknownDefault` error at the
first read of that binding.

With the `embed` feature, `aquifer::defaults!` reads the file at compile time, relative to the
crate's `Cargo.toml`, and parses it with the code that reads files at runtime, so a syntax
error (with its line and column) or a malformed `${…}` (with its key) is a compile error:

```rust,ignore
static DEFAULTS: Defaults = aquifer::defaults!("config/defaults.toml");

let manager = ConfigManager::builder()
    .defaults(&DEFAULTS)
    .file("app.toml")
    .env("APP_")
    .load()?;
```

The format is chosen by extension among the format features that are on, or named with
`format = Json5`. A custom format goes through `Defaults::parse::<MyFormat>(label, text)`
instead, which parses once when the manager is built.

**The file is compiled into the binary in plain text, so it must not hold secrets.** Write a
`${…}` placeholder for each one, resolved from the environment or another resolver.

Formats are types. The manager reads with a `FormatSet`, `Enabled` by default (every
built-in format whose feature is on), and every plan searches with it: a file's format is
picked through the set statically, and a reload runs with the same set. Pick another with
`.formats::<Toml>()` on the builder, which makes a `ConfigManager<Toml>`, or narrow one search
with `Files::new(dir, base).formats::<Yaml>()`.

With the `profiles` feature, a `ProfilePlan` loads a root file, then each selected profile's
files beside it, so a later profile wins:

```rust,ignore
let pattern = FilePattern::new("{base}-{name}")?; // application-dev.toml, ...
let select = Select::first([Selector::Given(cli), Selector::Env("APP_PROFILES".into())]);

let manager = ConfigManager::load(ProfilePlan::new(Files::new("config", "application"), pattern).profiles(select))?;
```

With `.includes("include")`, any loaded file may list others by name, through the same
pattern: `include = ["redis"]` in `application.toml` loads `application-redis.toml` below it.
A cycle is an error, and a file two profiles include merges again in the later profile.

`#[derive(Config)]` gives a config type its full static schema as constants: fields with
their serde names, types, docs, defaults and declaration positions, so editor tooling can
offer completions and validation without running the application. `#[config(path = "..")]`
also declares where the type lives, for `get_declared` and the other `*_declared` APIs.

## Formats

A format is a type from [`upwell-format`](https://crates.io/crates/upwell-format), re-exported by
aquifer, that decodes text through serde. Every format reads into the same tree, and a table
holds each key once: a repeated key is an error in every format, and so is a null one. A syntax
error gives the format, the location and at most a fixed reason, never the file's text.

With the `json5` feature, `.json` files are read by `Json5`, which reads everything JSON does and
also comments, trailing commas and unquoted keys. They are still written as strict JSON, by
`SonicJson` or `Json`, whenever one of those is on. Writing a setting back to such a file keeps
its comments.

### Exact floats: `float_roundtrip`

Without the `float_roundtrip` feature, `Json` may read a float slightly off, usually by one bit,
mostly one with 16 or 17 significant digits. Saving such a float to a file `Json` reads is then
refused with `WriteErrorKind::Verify`, and nothing is written. With the feature, every float
decodes to the nearest `f64`. It turns on no format. Parsing floats gets slower for every user of
`serde_json` in the build, since cargo shares its features.

A format of your own needs `Format` and serde decoding, and no aquifer trait:

```rust,ignore
use aquifer::{ConfigManager, Decode, Format, FormatError, FormatId, Toml};
use serde::de::DeserializeOwned;

struct Lines;

impl Format for Lines {
    const ID: FormatId = FormatId::new("lines");
    const EXTENSIONS: &'static [&'static str] = &["env"];
}

impl<T: DeserializeOwned> Decode<T> for Lines {
    fn decode(bytes: &[u8]) -> Result<T, FormatError> {
        // Drive `T::deserialize` with your parser's serde deserializer.
    }
}

let manager = ConfigManager::builder().file("app.toml").formats::<(Toml, Lines)>().load()?;
```

Aquifer drops the source of every `FormatError`, since a parser's message quotes the document.
The `aquifer::format` docs have a complete example.

## Reading values

Every typed read (`get`, `get_config`, `bind`, `decode`, ...) takes a `Codec`, which reads
one value out of the tree through a `ConfigReader`. The std scalars, `String`, `PathBuf`,
collections, tuples, `Option`, `Box` and `Secret<T>` have built-in impls, and
`#[derive(Config)]` implements `Codec` by reading the type through its serde `Deserialize`
impl. With the `serde` feature (on by default), a serde type from another crate reads as
`Serde<T>`, and `codec_via_serde!` implements `Codec` for serde types of your own:

```rust,ignore
use aquifer::{Codec, ConfigReader, Resolve, Serde, TemplateError};

let url = manager.get::<Serde<url::Url>>("server.url")?.0;

#[derive(serde::Deserialize)]
struct Retry { attempts: u32 }
aquifer::codec_via_serde!(Retry);

/// Read by hand, with no serde at all.
struct Listen { port: u16 }

impl Codec for Listen {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self { port: reader.get("port")? })
    }
}
```

`#[config(codec = manual)]` keeps a derived schema and defaults but leaves `Codec` to you,
for a type serde cannot read.

### Every serde type as a `Codec`: `serde-blanket`

The `serde-blanket` feature, off by default, implements `Codec` for every `Deserialize` type,
reading it through serde, so no type needs `Serde<T>`, `codec_via_serde!` or the derive to be
read. The built-in impls of the types serde reads (the std scalars, `String`, `PathBuf`,
collections, tuples, `Option`, `Box`, `Secret<T>`, `Zeroizing<T>`, `Duration` and the
`std::net` addresses) are compiled out in its favour; they read the same through serde, which
a table test holds them to. `ConfigValue`, which serde cannot read, has no `Codec` under the
blanket, so a raw subtree cannot be read as one.

It is the one feature that changes existing API instead of adding to it, the documented
exception to aquifer's rule that features only add API. Cargo turns a feature on for the whole
build, so its cost lands on every crate in the build once any of them enables it:

- A type that derives `Deserialize` cannot also have a `Codec` of its own: the two impls
  conflict.
- A type with a hand-written `Codec` and no `Deserialize` reads at the top level
  (`manager.get::<Listen>("listen")`), but not inside `Option`, `Box`, `Vec`, a map, a tuple
  or `Secret`, whose `Codec` then comes from serde. Read it with
  `reader.field("listen").map(Listen::decode).transpose()` instead of
  `reader.get::<Option<Listen>>("listen")`.
- `#[derive(Config)]` implements no `Codec`, since the blanket does, and
  `#[config(codec = manual)]` is a compile error: a type that is not `Deserialize` needs a
  hand-written `Config` beside its `Codec`.
- `codec_via_serde!` implements nothing and only checks that each type is a `Codec`, so a
  crate that uses it keeps compiling when another crate turns the blanket on.

## Secrets

Wrap a credential in `Secret<T>`. It binds exactly like `T`, from a file value, a `${…}`
placeholder or a default, with the same coercion, but its `Debug` prints `Secret(..)`, so a
`#[derive(Debug)]` config type, a log line or a panic message cannot show it. Read it with
`expose()`:

```rust,ignore
use aquifer::{Config, Secret};

#[derive(Debug, serde::Deserialize, Config)]
#[config(path = "db")]
struct Database {
    user: String,
    #[config(default = "${DB_PASSWORD}")]
    password: Secret<String>,
}

let db = manager.get_declared::<Database>()?;
connect(&db.user, db.password.expose());
```

`Secret<T>` has no `Display`, `Serialize`, `PartialEq` or `Hash`: a secret cannot be printed,
dumped or compared by accident. `#[derive(Config)]` marks its field `secret` in the schema.
Aquifer's own errors and logs name placeholder keys and types, never values, and a reload
remembers only a keyed hash of each placeholder value, to notice a change.

With the `zeroize` feature, `Secret<T>` implements `Zeroize`, and `Secret<Zeroizing<T>>`
(`zeroize::Zeroizing`) wipes the value on drop. That covers the bound value only: the merged
config tree aquifer keeps for reloads still holds the source text, so prefer `${DB_PASSWORD}`
in the file and the value in a resolver such as the environment. `Secret<T>` protects against
leaking a secret through output, not against reading process memory.

## Validation

A config can decode cleanly and still be wrong. With the `validate` feature,
`#[config(validate)]` makes `#[derive(Config)]` also expand [vetter](https://docs.rs/vetter)'s
rules, written as vetter documents them:

```rust,ignore
#[derive(serde::Deserialize, Config)]
#[config(path = "server", validate)]
struct Server {
    #[validate(length(min = 1, max = 253))]
    host: String,
    #[validate(range(min = 1, max = 65535))]
    port: u16,
    #[validate(nested)]
    pool: Pool, // `Pool` carries `#[config(validate)]` too
}
```

Every typed read and every reload staging then checks the value. A failure is
`ConfigErrorKind::Invalid`, listing every violation at its full config path (`server.port`,
`server.pool.max`) and never the value, and a reload it rejects keeps the previous value live.
Nothing is checked unless the type opts in, and a hand-written `impl Config` can override
`Config::validate` with any check. Don't also derive vetter's `Validate` on the type; a
`schema = check` function names vetter's `ValidationError`, so its crate depends on `vetter`
(`default-features = false`).

## Writing settings back

With the `write` feature, an application can save a setting the user changed at runtime to the
config file it was read from. Mark the files it may write; the edit goes to the writable file
with the highest precedence that exists, or creates the first one the plan requested:

```rust,ignore
let manager = ConfigManager::builder()
    .plan(Files::exact("/usr/share/app/config.toml"))         // shipped, never written
    .plan(Files::new(user_config_dir, "config").writable())    // created on first save
    .env("APP_")
    .load()?;
let reloader = Reloader::new(manager);
let appearance = reloader.bind_declared::<Appearance>()?;

let report = reloader.edit_file(|file| {
    file.set("appearance.mode", "dark")?;
    Ok::<_, aquifer::WriteError>(())
})?;

assert_eq!(appearance.get().mode, Mode::Dark);    // published before `edit_file` returns
if !report.shadowed.is_empty() {
    // APP_APPEARANCE__MODE still overrides the saved choice: tell the user.
}
```

- **One file, nothing copied.** The edit sees the file's own tree, and nothing from the
  environment, a default or another file is written into it.
- **Validated first.** The edited file is staged like any reload; an edit a bound type rejects
  fails, and the file is left untouched.
- **Atomic.** The file is replaced by renaming a fully written temporary file over it, after
  checking that it still holds what the edit read (`Conflict` otherwise; the edit is not run
  again).
- **Checked.** A path through a non-table, a field a bound type declares as `Secret<T>`, a
  `${…}` template in the file (unless the edit calls `replace_templates()`), and a value the
  format cannot write are refused. The written text must read back as the edit (`Verify`
  otherwise; see [`float_roundtrip`](#exact-floats-float_roundtrip) for long decimals in
  JSON).
- **In place.** Every built-in format keeps the file's comments and layout around the change. A
  format of your own is written back once it implements `Edit`, for example with `Rewrite`, which
  writes the whole file anew.
- `write_section(&value)` writes a `#[config(path = "..")]` type back, only the leaves that
  changed; `stage_edit(…)?.write()` writes without publishing, for a framework whose own
  reload picks the change up.

## Feature flags (`aquifer`)

| Feature | Default | Effect |
|---|---|---|
| `toml` | yes | `format::toml` and `Toml`, which joins the `Enabled` format set. |
| `yaml` | no | `format::yaml` and `Yaml` (`serde_yaml_ng`), which joins the `Enabled` format set. |
| `json` | no | `format::json` and `Json` (`.json`, `serde_json`), which joins the `Enabled` format set. |
| `json5` | no | `format::json5` and `Json5` (`.json5`, `json5`), which joins the `Enabled` format set and takes over reading `.json` files from `Json` and `SonicJson`, so they may use JSON5 syntax. `.json` files are still written as strict JSON when `json` or `sonic-rs` is on. |
| `ron` | no | `format::ron` and `Ron` (`.ron`, `ron`), which joins the `Enabled` format set. |
| `sonic-rs` | no | `format::sonic` and `SonicJson` (`.json`, `sonic-rs`), which joins the `Enabled` format set ahead of `Json`: with both on, `.json` files parse with `sonic-rs`. With `json5` on, `Json5` reads them, and `sonic-rs` still writes them. |
| `float_roundtrip` | no | `Json` decodes every float to the nearest `f64` (`serde_json`'s `float_roundtrip`). Turns on no format. See [Exact floats](#exact-floats-float_roundtrip). |
| `profiles` | no | `ProfilePlan`, `Select` and `Selector`: a root file, optionally chosen by an environment such as `APP_ENV`, then the profiles selected beside it (CLI, environment variable, or a key in the root file), and the files each one includes. |
| `watch` | no | `watch::NotifyWatcher` and `Reloader::watch()`: reload when a config file changes (`notify`), with no async runtime. |
| `tokio` | no | `aquifer::tokio`: `ReloadDriver` on a tokio runtime and a `SIGHUP` trigger (`tokio`). |
| `dirs` | yes | Application directories with native or XDG layouts (`etcetera`). |
| `serde` | yes | The serde bridge: `ConfigReader::serde`, `Serde<T>`, `codec_via_serde!`, the `Codec` impls of `Duration` and the `std::net` addresses, and `schema::trace`. Formats parse through serde either way. |
| `derive` | yes | `#[derive(Config)]` with static schema and defaults, and a `Codec` through serde (`aquifer-macros`; implies `serde`). |
| `embed` | no | `aquifer::defaults!`: a base defaults file read, parsed and checked at compile time and embedded as a static tree for `ConfigManagerBuilder::defaults` (`aquifer-macros`, which then compiles the parsers of the format features that are on for the build host too). |
| `validate` | no | `#[config(validate)]`: the derive also expands vetter's `#[validate(..)]` rules into `Config::validate`, so typed reads and reloads check the value (`vetter`, `vetter-macros-core`; implies `derive`). |
| `serde-blanket` | no | Every `Deserialize` type is a `Codec`, read through serde, in place of the built-in impls; the derive then implements no `Codec`. The one feature that changes existing API: see [Every serde type as a `Codec`](#every-serde-type-as-a-codec-serde-blanket) for its cost (implies `serde`). |
| `zeroize` | no | `Zeroize` for `Secret<T>`, and `Secret<Zeroizing<T>>` that wipes its value on drop (`zeroize`). |
| `write` | no | Writing settings back to a config file (aquifer#65): `File::writable` and `Files::writable` mark the files an application may write, and `Reloader::edit_file`, `edit_file_at`, `stage_edit` and `write_section` edit one of them in place, validate the edit like a reload, replace the file atomically and publish it. Every built-in format writes back. |

By default, `ConfigManager` and `Reloader` read with `Enabled`, the format set built from every
active format feature, in the order of the table above. To read one specific format, name it:
`ConfigManager<Toml>`, or a set such as `Cons<Toml, Json>`. Don't rely on `Enabled` for that,
since turning on another format feature, possibly through a dependency, changes it. With a
single format feature on, `ConfigManager` and `ConfigManager<Toml>` are the same type.

Reloads can be requested by anything that implements `Trigger` or `Watcher`, and a
`ReloadDriver` (std-only, on its own thread; or the tokio one) runs them one at a time with
bursts coalesced. Nothing is stored in `ConfigManager`: starting a driver returns a handle, and
dropping it stops the triggers.

```rust,ignore
let _watching = reloader.watch()?; // `watch` feature: reload on file changes, no runtime
```

## Development

```bash
just check   # every gate CI runs
cargo lint   # clippy with every feature but `serde-blanket`
just blanket # lint and test the `serde-blanket` build
```

The gates run every feature but `serde-blanket` together, and the blanket build on its own, so
both sets of `Codec` impls are linted and tested.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
