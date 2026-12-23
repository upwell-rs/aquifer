//! Layered, typed configuration.
//!
//! The **parser** is the format-agnostic core: a normalized [`ConfigValue`] tree, a
//! placeholder grammar (`${KEY}` / `${KEY:default}`), a [`Resolver`] chain, and [`decode`],
//! which reads any [`Codec`] out of the tree, resolving placeholders *while* it reads. The
//! [`ConfigManager`] discovers, merges and reads config files, and the [`Reloader`] re-reads
//! them and publishes changed values into typed [`Live`] handles. With the `dirs` feature,
#![cfg_attr(
    feature = "dirs",
    doc = "[`Directories`] locates the application's directories for `${@config}`, `${@runtime}`, ..."
)]
// Without `dirs` the type does not exist, so the sentence names it without linking to it.
#![cfg_attr(
    not(feature = "dirs"),
    doc = "`Directories` locates the application's directories for `${@config}`, `${@runtime}`, ..."
)]
//!
//! Automatic reloads are pluggable: a [`Trigger`] or [`Watcher`] requests them and a
//! [`ReloadDriver`] runs them one at a time, on its own thread with only `std`. The `watch`
//! feature adds `watch::NotifyWatcher` and `Reloader::watch`, and the `tokio` feature adds
//! `aquifer::tokio` with a driver for a tokio runtime and a `SIGHUP` trigger. Without those
//! features aquifer depends on no runtime.
//!
//! Files are read by the formats of [`format`](mod@format), which are `upwell-format`'s. A table holds each
//! key once, so a repeated key is an error, and with the `json5` feature `.json` files are read
//! by `Json5`. A format of your own implements [`Format`] and [`Decode`].
//!
//! The `float_roundtrip` feature, off by default and adding no format, makes `Json` decode every
//! float to the nearest `f64`. Without it, a float with many digits may read slightly off, and
//! saving one to a file `Json` reads is refused with `WriteErrorKind::Verify`, with nothing
//! written. With it, parsing floats is slower for every user of `serde_json` in the build, since
//! cargo shares its features.
//!
//! The parser's substitution failure type is [`TemplateError`]; loading and reading report
//! [`ConfigError`]; reloads report [`ReloadError`]; writing a tree back to text with a
//! [`Render`] format reports [`RenderError`]. With the `write` feature, writing settings back
//! to a config file reports `WriteError`.
//!
//! # Reading values
//!
//! Every typed read goes through [`Codec`], which reads one value out of the tree with a
//! [`ConfigReader`]. The std scalars, strings, paths, collections, tuples, `Option`, `Box` and
//! [`Secret`] have built-in impls. With the `serde` feature (on by default) a reader can also
//! hand its node to serde: `Serde<T>` reads any `Deserialize` type, such as one from another
//! crate, and `codec_via_serde!` implements `Codec` for your own serde types.
//!
//! The `serde-blanket` feature, off by default, makes every `Deserialize` type a `Codec`,
//! read through serde, and compiles out the built-in impls of the types serde reads, which
//! then read through their `Deserialize` impls with the same results. [`ConfigValue`], which
//! serde cannot read, is then no `Codec` at all. It is the one feature that changes existing
//! API rather than adding to it, for every crate in the build: a type that derives
//! `Deserialize` cannot have a `Codec` of its own, and a type with a hand-written
//! `Codec` reads at the top level but not inside `Option`, `Box`, `Vec`, a map, a tuple or
//! `Secret`. `#[derive(Config)]` then implements no `Codec`, `codec_via_serde!` implements
//! nothing, and `#[config(codec = manual)]` is an error.
//!
//! # Config types
//!
//! A config type is a [`Codec`] and a [`Config`](trait@Config), which names it and carries its
//! defaults and schema. With the `derive` feature, `#[derive(Config)]` implements both, reading
//! the type through its serde `Deserialize` impl, with the type's static [`schema`] and
//! defaults as constants, and `#[config(path = "..")]` also implements [`ConfigPath`]:
//!
#![cfg_attr(
    all(feature = "derive", feature = "toml"),
    doc = r#"```
use aquifer::{Config, ConfigManager, Toml};

/// The HTTP server.
#[derive(serde::Deserialize, Config)]
#[config(path = "app.http")]
struct Http {
    /// Port to listen on.
    #[config(default = "8080")]
    port: u16,
}

let manager = ConfigManager::<Toml>::from_str("[app.http]\n")?;

assert_eq!(manager.get_declared::<Http>()?.port, 8080);
assert_eq!(Http::SCHEMA.docs, "The HTTP server.");
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
//!
//! A field holding another config section fills that section's defaults too when it is
//! marked `#[config(nested)]`, directly or through `Arc`, `Box` or `Option`. An absent
//! section is created, unless the field is an `Option`, which stays `None`:
//!
#![cfg_attr(
    all(feature = "derive", feature = "toml"),
    doc = r#"```
use aquifer::{Config, ConfigManager, Toml};

#[derive(serde::Deserialize, Config)]
#[config(path = "app")]
struct App {
    #[config(nested)]
    database: Box<Database>,
    #[config(nested)]
    cache: Option<Cache>,
}

#[derive(serde::Deserialize, Config)]
struct Database {
    #[config(default = "4")]
    pool: u16,
}

#[derive(serde::Deserialize, Config)]
struct Cache {
    #[config(default = "60")]
    ttl_secs: u32,
}

let manager = ConfigManager::<Toml>::from_str("[app]\n")?;
let app = manager.get_declared::<App>()?;

assert_eq!(app.database.pool, 4);
assert!(app.cache.is_none());
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
//!
//! `#[config(codec = manual)]` keeps the schema and defaults but leaves `Codec` to you, for a
//! type serde cannot read or one you would rather read by hand (not with `serde-blanket`):
//!
#![cfg_attr(
    all(feature = "derive", feature = "toml", not(feature = "serde-blanket")),
    doc = r#"```
use aquifer::{Codec, Config, ConfigManager, ConfigReader, Resolve, TemplateError, Toml};

#[derive(Config)]
#[config(path = "app.pool", codec = manual)]
struct Pool {
    #[config(default = "4")]
    size: u16,
}

impl Codec for Pool {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self { size: reader.get("size")? })
    }
}

let manager = ConfigManager::<Toml>::from_str("[app.pool]\n")?;

assert_eq!(manager.get_declared::<Pool>()?.size, 4);
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
//!
//! # Validation
//!
//! Every typed read and every reload staging passes the decoded value to
//! [`Config::validate`], which accepts everything unless the type overrides it. A rejected
//! value is a [`ConfigErrorKind::Invalid`] naming every [`Violation`] at its full config path,
//! never its value, and a reload it rejects keeps the previous value live.
//!
//! With the `validate` feature, `#[config(validate)]` opts a derived type in: the derive also
//! expands [vetter](https://docs.rs/vetter)'s rules, written in `#[validate(..)]` attributes as
//! vetter documents them, and fills the hook with them:
//!
#![cfg_attr(
    all(feature = "validate", feature = "toml"),
    doc = r#"```
use aquifer::{Config, ConfigErrorKind, ConfigManager, Toml, Violation};

#[derive(serde::Deserialize, Config)]
#[config(path = "server", validate)]
struct Server {
    #[validate(length(min = 1, max = 253))]
    host: String,
    #[validate(range(min = 1, max = 65535))]
    port: u16,
}

let manager = ConfigManager::<Toml>::from_str("[server]\nhost = \"\"\nport = 0\n")?;
let Err(error) = manager.get_declared::<Server>() else { panic!("both fields are invalid") };
let ConfigErrorKind::Invalid { invalid, .. } = error.kind() else { panic!("{error}") };
let paths: Vec<&str> = invalid.iter().map(Violation::path).collect();

assert_eq!(paths, ["server.host", "server.port"]);
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
//!
//! - A type without `#[config(validate)]` is never checked, and its `#[validate(..)]`
//!   attributes do nothing. Without the feature, `#[config(validate)]` is a compile error.
//! - A `#[validate(nested)]` field's type needs `#[config(validate)]` too; otherwise the
//!   derive fails to compile, naming the missing `Validate` impl.
//! - Don't also derive vetter's `Validate` on such a type: the derive already implements it.
//! - A `#[validate(schema = check)]` function returns vetter's `ValidationError`, so a crate
//!   that writes one depends on `vetter` itself, with `default-features = false`.
//! - With vetter's `ValidateExt` in scope too, `value.validate()` is ambiguous between the two
//!   traits: call `Config::validate(&value)`.
//!
//! A hand-written `impl Config` overrides [`Config::validate`] with any check, recording each
//! violation with [`Invalid::push`].
//!
//! # Base defaults
//!
//! An application can own one base config, set with [`ConfigManagerBuilder::defaults`], which
//! states its defaults per path in one place. Every plan and source merges over it whatever the
//! call order, and the field defaults of the bound types fill only what it leaves out: field
//! defaults, then the base, then each plan and source in turn. It is listed first in
//! [`sources`](ConfigManager::sources) and is never written back. The keys it sets under a
//! bound type's path are checked against that type, so a misspelled field is an error rather
//! than a silently unused default.
//!
//! With the `embed` feature, `aquifer::defaults!` reads the file at compile time, relative to
//! the crate's `Cargo.toml`, and parses it with the same code that reads files at runtime. A
//! syntax error (with its line and column) or a malformed `${…}` placeholder (with its key) is
//! a compile error, and loading never parses the file again:
//!
#![cfg_attr(
    all(feature = "embed", feature = "toml"),
    doc = r#"```
use aquifer::sources::Memory;
use aquifer::{ConfigManager, Defaults, Toml};

static DEFAULTS: Defaults = aquifer::defaults!("tests/fixtures/defaults.toml");

let manager = ConfigManager::builder()
    .defaults(&DEFAULTS)
    .source(Memory::new(Toml, "name = \"mine\"\n"))
    .load()?;

assert_eq!(manager.get::<String>("name")?, "mine");
assert_eq!(manager.get::<String>("server.host")?, "localhost");
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
//!
//! A format the macro cannot run, such as one of your own, goes through [`Defaults::parse`],
//! which parses the text once, when the manager is built.
//!
//! **The file is compiled into the binary in plain text,** whichever way it is read, so it
//! must not hold secrets: write a `${…}` placeholder for each, resolved from the environment
//! or another resolver when the value is read.
//!
//! # Secrets
//!
//! Wrap a credential in [`Secret<T>`] to keep it out of formatted output. A `Secret<T>` field
//! binds exactly like a `T` field, from a file value, a `${…}` placeholder or a default, but
//! its `Debug` prints `Secret(..)`, and the value is read with [`Secret::expose`]. It has no
//! `Display`, `Serialize`, `PartialEq` or `Hash`, so it cannot be printed, dumped or compared
//! by accident. `#[derive(Config)]` marks a field whose type names `Secret` as
//! [`secret`](schema::FieldSchema::secret) in the schema, and hides its default in `Debug`.
//!
//! Aquifer itself keeps resolved values out of its errors, logs and reload state: an error
//! names a placeholder key or a type, never a value, and a reload remembers only a keyed hash
//! of each placeholder value it resolved, to notice when one changes.
//!
//! With the `zeroize` feature, `Secret<T>` implements `Zeroize`, and a
//! `Secret<Zeroizing<T>>` field wipes its value when it is dropped:
//!
#![cfg_attr(
    all(feature = "zeroize", feature = "serde"),
    doc = r#"```
use aquifer::{ConfigValue, ResolverChain, Secret, decode};
use zeroize::Zeroizing;

#[derive(Debug, serde::Deserialize)]
struct Database {
    password: Secret<Zeroizing<String>>,
}

aquifer::codec_via_serde!(Database);

let tree = ConfigValue::Table(vec![("password".to_string(), ConfigValue::parsed_str("hunter2")?)]);
let database: Database = decode(&tree, &ResolverChain::empty())?;

assert_eq!(database.password.expose().as_str(), "hunter2");
# Ok::<(), aquifer::TemplateError>(())
```"#
)]
//!
//! Neither wipes everything. `Secret<T>` covers only the bound value: the merged config tree,
//! which [`ConfigManager`] and [`Reloader`] keep to read and re-read from, still holds the
//! text a secret was read from, as do the strings your resolvers return, a
//! [`ResolvedConfig`](condition::ResolvedConfig) you render, and any intermediate buffers
//! freed while a value was rendered. Keep secrets in a resolver such as the
//! environment rather than in a config file when that matters, and treat `Secret<T>` as
//! protection against leaking through output, not against reading process memory.
//!
//! # Writing settings back
//!
//! With the `write` feature, `File::writable` and `Files::writable` mark the files an
//! application may write, and `Reloader::edit_file` edits one of them in place: the edit sees
//! the file's own tree alone, is validated like a reload before anything is written, replaces
//! the file atomically, and is published to every [`Live`] handle before it returns. See the
//! `write` module for the checks an edit runs and the report it returns.
//!
#![cfg_attr(
    all(feature = "write", feature = "toml"),
    doc = r#"```
use aquifer::{ConfigManager, Files, Reloader, Toml, WriteError};

let dir = tempfile::tempdir()?;
let manager = ConfigManager::builder()
    .formats::<Toml>()
    .plan(Files::new(dir.path(), "config").writable())
    .load()?;
let reloader = Reloader::new(manager);

let report = reloader.edit_file(|file| {
    file.set("appearance.mode", "dark")?;
    Ok::<_, WriteError>(())
})?;

assert!(report.created);
assert_eq!(reloader.get::<String>("appearance.mode")?, "dark");
assert_eq!(std::fs::read_to_string(dir.path().join("config.toml"))?, "[appearance]\nmode = \"dark\"\n");
# Ok::<(), Box<dyn std::error::Error>>(())
```"#
)]

mod codec;
pub mod condition;
#[cfg(feature = "serde")]
mod de;
mod defaults;
#[cfg(feature = "dirs")]
pub mod dirs;
mod error;
pub mod format;
mod managed;
mod provider;
pub mod reload;
mod resolve;
pub mod schema;
mod secret;
pub mod sources;
#[cfg(all(
    test,
    any(
        feature = "toml",
        feature = "yaml",
        feature = "json",
        feature = "json5",
        feature = "ron",
        feature = "sonic-rs",
        feature = "write"
    )
))]
mod test_support;
#[cfg(feature = "tokio")]
pub mod tokio;
mod trigger;
#[cfg(feature = "watch")]
pub mod watch;
#[cfg(feature = "write")]
pub mod write;

#[cfg(feature = "derive")]
pub use aquifer_macros::Config;
#[cfg(all(test, not(feature = "derive")))]
use aquifer_macros::Config;
#[cfg(feature = "embed")]
pub use aquifer_macros::defaults;

#[cfg(test)]
extern crate self as aquifer;

/// Support items for `#[derive(Config)]` output. Not public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::defaults::{Direct, NestedDefaults, Optional, Pointer};
    #[cfg(feature = "validate")]
    pub use crate::managed::invalid_from_vetter;
    #[cfg(feature = "validate")]
    pub use vetter;
}

pub use aquifer_value::{
    ConfigStr, ConfigValue, ParseError, ParseErrorKind, Placeholder, Segment, StaticValue,
};
#[cfg(feature = "serde")]
pub use codec::Serde;
pub use codec::{Codec, ConfigReader, MapReader, NodeKind, SeqReader, decode, decode_in};
#[cfg(feature = "serde")]
pub use de::ValueDeserializer;
pub use defaults::{DefaultSpec, EnumTag, FieldDefault};
#[cfg(feature = "dirs")]
pub use dirs::{DirKind, Directories, DirectoriesError};
pub use error::{TemplateError, TemplateErrorKind};
pub use provider::ProviderError;
pub use reload::{Changed, Live, ReloadError, Reloader, StagedReload};
pub use resolve::{EnvResolver, MapResolver, Resolve, ResolveCtx, Resolver, ResolverChain};
pub use secret::Secret;

#[cfg(feature = "json")]
pub use format::Json;
#[cfg(feature = "json5")]
pub use format::Json5;
#[cfg(feature = "ron")]
pub use format::Ron;
#[cfg(feature = "sonic-rs")]
pub use format::SonicJson;
#[cfg(feature = "toml")]
pub use format::Toml;
#[cfg(feature = "yaml")]
pub use format::Yaml;
pub use format::{
    ConfigFormats, Cons, Decode, Enabled, Format, FormatError, FormatErrorKind, FormatId,
    FormatSet, Nil, Render, RenderError, RenderErrorKind, RenderSet,
};
#[cfg(feature = "write")]
pub use format::{Edit, EditSet};
pub use managed::{
    Config, ConfigBinding, ConfigDefaults, ConfigError, ConfigErrorKind, ConfigManager,
    ConfigManagerBuilder, ConfigOverlay, ConfigOverlayError, ConfigPath, Defaults,
    DirectoriesResolver, IncludeError, Invalid, SelectionError, Violation,
};
// The loading primitives an application names next to `ConfigManager`, and the profile plan
// built from them. Every other source and plan type stays under `aquifer::sources`.
#[cfg(feature = "write")]
pub use sources::WriteTarget;
pub use sources::{FilePattern, Files};
#[cfg(feature = "profiles")]
pub use sources::{ProfilePlan, Select, Selector};
pub use trigger::{
    AsyncReloadTarget, DriverHandle, ReloadCause, ReloadDriver, ReloadRequests, ReloadSummary,
    ReloadTarget, Trigger, TriggerError, WatchHint, Watcher,
};
#[cfg(feature = "write")]
pub use write::{FileEdit, StagedEdit, WriteError, WriteErrorKind, WriteReport};
