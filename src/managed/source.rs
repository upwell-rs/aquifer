//! The manager: the merged tree, how it was read, and the bindings over it.

mod bindings;
mod load;
mod read;
mod tree;

use crate::format::Enabled;
#[cfg(feature = "write")]
use crate::sources::write::Candidate;
use crate::sources::{BoxedPlan, Origin};
use crate::{ConfigValue, Resolver, ResolverChain, WatchHint};

use super::{BaseLayer, ConfigBinding};

pub(crate) use tree::{ensure_path_mut, merge_document, merge_into};

/// The merged configuration tree, read with the formats of the set `S`.
///
/// Load one with [`ConfigManager::load`] or [`ConfigManager::builder`], from the plans and
/// sources of [`aquifer::sources`](crate::sources):
///
#[cfg_attr(
    feature = "toml",
    doc = r#"```
use aquifer::{ConfigManager, Files};

let manager = ConfigManager::load(Files::new("config", "app"))?;
# Ok::<(), aquifer::ConfigError>(())
```"#
)]
///
/// The set is a static choice: a file's format is found by recursing through `S`'s types.
/// The manager keeps the plan's final state, and a reload runs that plan again with the same
/// `S`, as does a [`Reloader`](crate::Reloader), which keeps `S` too. By default it is
/// [`Enabled`], built from every active format feature. To pick a specific format, name it:
/// `ConfigManager<Toml>`, or `builder().formats::<Toml>()`, reads TOML alone, whatever other
/// format features a dependency turns on. With a single format feature on, `ConfigManager`
/// and `ConfigManager<Toml>` are the same type.
///
/// # Precedence
///
/// A **layer** is one source that was read and merged. A later layer deep-merges over every
/// earlier one: tables merge key by key, and a scalar or an array replaces whatever is below
/// it. A source whose whole document reads as null, such as an empty YAML file, sets nothing and
/// leaves every layer below it in place. Layers are ordered as follows:
///
/// 1. Chained plans run in builder order: with `.plan(a).plan(b)`, `b` wins.
/// 2. Within a plan, rounds run in order.
/// 3. Within a round, sources and layered probes merge in request order.
/// 4. A probe is a layer only when layered.
///
/// Three more inputs sit outside the plan:
///
/// - The base [`defaults`](crate::ConfigManagerBuilder::defaults) are the first layer, below
///   every plan, and the plans see them.
/// - A staged [`ConfigOverlay`](crate::ConfigOverlay) merges above every layer.
/// - Bound defaults ([`with_config`](Self::with_config)) fill only the leaves still missing,
///   below every layer.
pub struct ConfigManager<S = Enabled> {
    root: ConfigValue,
    resolvers: ResolverChain,
    /// The load's plan in its final state; a reload runs it again with `S`.
    plan: BoxedPlan<S>,
    /// Each layer's origin, in merge order.
    sources: Vec<Origin>,
    /// What the load looked at: every requested source's hint, present or not, and the plan's.
    watch: Vec<WatchHint>,
    /// Every write target the load layered, present or not, in merge order.
    #[cfg(feature = "write")]
    writable: Vec<Candidate>,
    /// The config types registered at property paths, whose defaults are seeded into the
    /// tree so one path's default may reference another.
    bindings: Vec<ConfigBinding>,
    /// The base defaults every run starts from, converted once for the load and its reloads.
    base: Option<BaseLayer>,
}

impl<S> ConfigManager<S> {
    /// Replaces the chain consulted during placeholder substitution.
    pub fn with_resolvers(mut self, resolvers: ResolverChain) -> Self {
        self.resolvers = resolvers;

        self
    }

    /// Appends a [`Resolver`] to the chain consulted during placeholder substitution. Later
    /// resolvers are tried only when earlier resolvers have no value.
    pub fn with_resolver(mut self, resolver: Box<dyn Resolver>) -> Self {
        self.resolvers.0.push(resolver);

        self
    }

    /// Whether `path` resolves to a present subtree.
    pub fn contains(&self, path: &str) -> bool {
        self.root.get_path(path).is_some()
    }

    /// Where each layer of the loaded tree came from, in merge order: files, in-memory
    /// documents, environment variables and custom sources. A reload runs the plan again, so a
    /// [`Reloader`](crate::Reloader) reports the origins of its committed tree.
    pub fn sources(&self) -> &[Origin] {
        &self.sources
    }

    /// What a watcher should observe so that a change triggers a reload: every source the load
    /// requested, present or not, and what its plan watched, deduplicated.
    pub fn watch_hints(&self) -> &[WatchHint] {
        &self.watch
    }

    /// Every write target the load layered, present or not, in merge order.
    #[cfg(feature = "write")]
    pub(crate) fn write_candidates(&self) -> &[Candidate] {
        &self.writable
    }

    /// The merged tree as loaded.
    pub(crate) fn root(&self) -> &ConfigValue {
        &self.root
    }

    /// The chain placeholders resolve against.
    pub(crate) fn resolvers(&self) -> &ResolverChain {
        &self.resolvers
    }

    /// The base defaults' tree, which typed reads check against the bound types.
    pub(crate) fn base_tree(&self) -> Option<&ConfigValue> {
        self.base.as_ref().map(BaseLayer::tree)
    }
}

#[cfg(test)]
mod tests;
