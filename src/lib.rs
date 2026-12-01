//! Layered, typed configuration.
//!
//! The **parser** is the format-agnostic core: a normalized [`ConfigValue`] tree, a
//! placeholder grammar (`${KEY}` / `${KEY:default}`), a [`Resolver`] chain, and a custom
//! [`from_value`] deserializer that resolves placeholders *while* deserializing. The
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
//! The parser's substitution failure type is [`TemplateError`]; loading and reading report
//! [`ConfigError`]; reloads report [`ReloadError`]; writing a tree back to text with a
//! [`Render`] format reports [`RenderError`].
//!
//! # Config types
//!
//! A config type is `Deserialize` and [`ConfigProperties`]. With the `derive` feature,
//! `#[derive(Config)]` implements it with the type's static [`schema`] and defaults as
//! constants, and `#[config(path = "..")]` also implements [`ConfigPath`]:
//!
#![cfg_attr(
    all(feature = "derive", feature = "toml"),
    doc = r#"```
use aquifer::{Config, ConfigManager, ConfigProperties, Toml};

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

pub mod condition;
mod de;
mod defaults;
#[cfg(feature = "dirs")]
pub mod dirs;
mod error;
pub mod format;
mod managed;
mod parse;
mod provider;
pub mod reload;
mod resolve;
pub mod schema;
pub mod sources;
#[cfg(feature = "tokio")]
pub mod tokio;
mod trigger;
mod value;
#[cfg(feature = "watch")]
pub mod watch;

#[cfg(feature = "derive")]
pub use aquifer_macros::Config;
#[cfg(all(test, not(feature = "derive")))]
use aquifer_macros::Config;

#[cfg(test)]
extern crate self as aquifer;
pub use de::{ValueDeserializer, from_value, from_value_in};
pub use defaults::{DefaultSpec, EnumTag};
#[cfg(feature = "dirs")]
pub use dirs::{DirKind, Directories, DirectoriesError};
pub use error::{TemplateError, TemplateErrorKind};
pub use provider::ProviderError;
pub use reload::{Changed, Live, ReloadError, Reloader, StagedReload};
pub use resolve::{EnvResolver, MapResolver, ResolveCtx, Resolver, ResolverChain};
pub use value::{ConfigStr, ConfigValue, Placeholder, Segment};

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
    Cons, Enabled, Format, FormatId, FormatSet, Nil, Render, RenderError, RenderErrorKind,
    RenderSet,
};
pub use managed::{
    ConfigBinding, ConfigDefaults, ConfigError, ConfigManager, ConfigManagerBuilder, ConfigOverlay,
    ConfigOverlayError, ConfigPath, ConfigProperties, DirectoriesResolver, IncludeError,
    SelectionError,
};
// The loading primitives an application names next to `ConfigManager`, and the profile plan
// built from them. Every other source and plan type stays under `aquifer::sources`.
pub use sources::{FilePattern, Files};
#[cfg(feature = "profiles")]
pub use sources::{ProfilePlan, Select, Selector};
pub use trigger::{
    AsyncReloadTarget, DriverHandle, ReloadCause, ReloadDriver, ReloadRequests, ReloadSummary,
    ReloadTarget, Trigger, TriggerError, WatchHint, Watcher,
};
