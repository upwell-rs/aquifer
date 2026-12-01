//! Building a manager from plans composed in precedence order, over a static format set.

use std::any::type_name;
use std::fmt;
use std::marker::PhantomData;

use tracing::info;

use super::discovery;
use super::{ConfigError, ConfigManager};
use crate::format::{Enabled, FormatSet};
use crate::sources::{BoxedPlan, Chain, Nothing, Phase, Plan, Single, Source};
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
#[must_use = "a builder loads nothing until `load` is called"]
pub struct ConfigManagerBuilder<P, S = Enabled> {
    plan: P,
    resolvers: ResolverChain,
    formats: PhantomData<fn() -> S>,
}

impl ConfigManager {
    /// A builder with no plans, the [`Enabled`] set, and the default (environment) resolver
    /// chain.
    pub fn builder() -> ConfigManagerBuilder<Nothing> {
        ConfigManagerBuilder {
            plan: Nothing,
            resolvers: ResolverChain::env_default(),
            formats: PhantomData,
        }
    }

    /// Runs `plan` with the [`Enabled`] set and the default (environment) resolver chain:
    /// `builder().plan(plan).load()`.
    pub fn load(plan: impl Plan) -> Result<Self, ConfigError> {
        Self::builder().plan(plan).load()
    }
}

impl<P, S: FormatSet> ConfigManagerBuilder<P, S> {
    /// Runs `plan` after the plans before it, so its layers win.
    pub fn plan<Q>(self, plan: Q) -> ConfigManagerBuilder<Chain<P, Q>, S> {
        ConfigManagerBuilder {
            plan: Chain::new(self.plan, plan),
            resolvers: self.resolvers,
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

    /// Reads with the set `T` instead, such as `.formats::<Cons<Json5, Enabled>>()`: every
    /// plan searches with it, and the manager, and so its reloads, keep it as a type.
    pub fn formats<T: FormatSet>(self) -> ConfigManagerBuilder<P, T> {
        ConfigManagerBuilder {
            plan: self.plan,
            resolvers: self.resolvers,
            formats: PhantomData,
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

impl<P: Plan<S>, S: FormatSet> ConfigManagerBuilder<P, S> {
    /// Runs the plans for the initial load with the set `S` and keeps their final state, which
    /// every reload runs again with the same `S`.
    pub fn load(self) -> Result<ConfigManager<S>, ConfigError> {
        let (discovered, plan) = discovery::read::<S, _>(self.plan, Phase::Load, &self.resolvers)?;

        info!(target: "aquifer", sources = discovered.sources.len(), "config loaded");

        Ok(ConfigManager::loaded(
            discovered,
            BoxedPlan::new(plan),
            self.resolvers,
        ))
    }
}

impl<P, S> fmt::Debug for ConfigManagerBuilder<P, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigManagerBuilder")
            .field("formats", &type_name::<S>())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
