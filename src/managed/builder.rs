//! Building a manager from plans composed in precedence order, over a static format set.

use std::any::type_name;
use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;
use std::path::PathBuf;

use tracing::info;

use super::discovery;
use super::{BaseLayer, ConfigError, ConfigManager, Defaults};
use crate::format::{ConfigFormats, Enabled};
use crate::sources::{BoxedPlan, Chain, Env, Files, Nothing, Phase, Plan, Single, Source};
use crate::{Resolver, ResolverChain};

/// Builds a [`ConfigManager<S>`] from plans composed in precedence order, over the format set
/// `S`.
///
/// Start one with [`ConfigManager::builder`], which reads with [`Enabled`];
/// [`formats::<T>()`](Self::formats) picks another set, as a type. Each [`plan`](Self::plan) or
/// [`source`](Self::source) runs after the ones before it, so its layers win. [`load`](Self::load)
/// needs every plan to be a [`Plan<S>`](Plan) for the final set.
///
#[cfg_attr(
    feature = "toml",
    doc = r#"```
use aquifer::sources::Memory;
use aquifer::{ConfigManager, Files, Toml};

let manager = ConfigManager::builder()
    .formats::<Toml>()
    .plan(Files::new("config", "app"))
    .source(Memory::new(Toml, "[server]\nport = 8080\n").labelled("overrides"))
    .load()?;

assert_eq!(manager.get::<u16>("server.port")?, 8080);
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
///
/// [`file`](Self::file) and [`env`](Self::env) are the shorthands for the usual layout: one
/// required file, then the environment variables with a prefix over it, so `APP_SERVER__PORT`
/// overrides `server.port`.
///
#[cfg_attr(
    feature = "toml",
    doc = r#"```
use aquifer::ConfigManager;

let dir = tempfile::tempdir().expect("a temp dir");
let path = dir.path().join("app.toml");
std::fs::write(&path, "[server]\nport = 8080\n").expect("write the file");

let manager = ConfigManager::builder().file(&path).env("APP_").load()?;

assert!(manager.contains("server.port"));
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
#[must_use = "a builder loads nothing until `load` is called"]
pub struct ConfigManagerBuilder<P, S = Enabled> {
    plan: P,
    resolvers: ResolverChain,
    defaults: Option<Defaults>,
    formats: PhantomData<fn() -> S>,
}

impl ConfigManager {
    /// A builder with no plans, the [`Enabled`] set, and the default (environment) resolver
    /// chain.
    pub fn builder() -> ConfigManagerBuilder<Nothing> {
        ConfigManagerBuilder {
            plan: Nothing,
            resolvers: ResolverChain::env_default(),
            defaults: None,
            formats: PhantomData,
        }
    }

    /// Runs `plan` with the [`Enabled`] set and the default (environment) resolver chain:
    /// `builder().plan(plan).load()`.
    pub fn load(plan: impl Plan) -> Result<Self, ConfigError> {
        Self::builder().plan(plan).load()
    }
}

impl<P, S: ConfigFormats> ConfigManagerBuilder<P, S> {
    /// Runs `plan` after the plans before it, so its layers win.
    pub fn plan<Q>(self, plan: Q) -> ConfigManagerBuilder<Chain<P, Q>, S> {
        ConfigManagerBuilder {
            plan: Chain::new(self.plan, plan),
            resolvers: self.resolvers,
            defaults: self.defaults,
            formats: PhantomData,
        }
    }

    /// Reads `source` after the plans before it: [`plan`](Self::plan) with a [`Single`].
    pub fn source<T: Source + Clone>(
        self,
        source: T,
    ) -> ConfigManagerBuilder<Chain<P, Single<T>>, S> {
        self.plan(Single(source))
    }

    /// Reads exactly the file `path` after the plans before it: [`plan`](Self::plan) with
    /// [`Files::exact`]. The file is required, and the format of `S` that claims its extension
    /// parses it; an extension no format claims fails the load with
    /// [`ConfigErrorKind::UnsupportedFormat`](crate::ConfigErrorKind::UnsupportedFormat).
    pub fn file(self, path: impl Into<PathBuf>) -> ConfigManagerBuilder<Chain<P, Files>, S> {
        self.plan(Files::exact(path))
    }

    /// Reads the environment variables whose names start with `prefix` after the plans before
    /// it, so they win over every file before them: [`source`](Self::source) with
    /// [`Env::prefixed`], which describes how names map to paths.
    pub fn env(
        self,
        prefix: impl Into<Cow<'static, str>>,
    ) -> ConfigManagerBuilder<Chain<P, Single<Env>>, S> {
        self.source(Env::prefixed(prefix))
    }

    /// Reads with the set `T` instead, such as `.formats::<Cons<Json5, Enabled>>()`: every
    /// plan searches with it, and the manager, and so its reloads, keep it as a type.
    pub fn formats<T: ConfigFormats>(self) -> ConfigManagerBuilder<P, T> {
        ConfigManagerBuilder {
            plan: self.plan,
            resolvers: self.resolvers,
            defaults: self.defaults,
            formats: PhantomData,
        }
    }

    /// Sets the base [`Defaults`], replacing any set before: the first layer of the load and of
    /// every reload, below every plan and source whatever the call order, and above the field
    /// defaults of the bound types. Plans see it while they run, it is listed first in
    /// [`sources`](ConfigManager::sources), and it is never written back.
    ///
    /// The keys it sets under a bound type's path must be fields of that type (or their serde
    /// aliases): the first typed read of that binding fails with
    /// [`UnknownDefault`](crate::ConfigErrorKind::UnknownDefault) otherwise.
    ///
    /// Pass a `static` built by `aquifer::defaults!` (the `embed` feature) as
    /// `.defaults(&DEFAULTS)`, or a [`Defaults::parse`] result. The base is compiled into the
    /// binary in plain text, so keep secrets out of it and use `${…}` placeholders for them.
    pub fn defaults(self, defaults: impl Into<Defaults>) -> Self {
        Self {
            defaults: Some(defaults.into()),
            ..self
        }
    }

    /// Replaces the resolver chain, used while loading (such as for profile selectors) and
    /// afterwards for placeholders.
    pub fn resolvers(self, resolvers: ResolverChain) -> Self {
        Self { resolvers, ..self }
    }

    /// Appends `resolver` to the chain; it is consulted when the ones before it have no value.
    pub fn resolver(mut self, resolver: Box<dyn Resolver>) -> Self {
        self.resolvers.0.push(resolver);

        self
    }
}

impl<P: Plan<S>, S: ConfigFormats> ConfigManagerBuilder<P, S> {
    /// Runs the plans for the initial load with the set `S` and keeps their final state, which
    /// every reload runs again with the same `S`.
    pub fn load(self) -> Result<ConfigManager<S>, ConfigError> {
        let base = self.defaults.as_ref().map(BaseLayer::new);
        let (discovered, plan) =
            discovery::read::<S, _>(self.plan, Phase::Load, &self.resolvers, base.as_ref())?;

        info!(target: "aquifer", sources = discovered.sources.len(), "config loaded");

        Ok(ConfigManager::loaded(
            discovered,
            BoxedPlan::new(plan),
            self.resolvers,
            base,
        ))
    }
}

impl<P, S> fmt::Debug for ConfigManagerBuilder<P, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigManagerBuilder")
            .field("formats", &type_name::<S>())
            .field("defaults", &self.defaults)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
