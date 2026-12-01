//! The manager: the merged tree, how it was read, and the bindings over it.

mod bindings;
mod load;
mod read;
mod tree;

use std::marker::PhantomData;
use std::path::PathBuf;

use crate::format::Enabled;
use crate::{ConfigValue, Resolver, ResolverChain};

use super::ConfigBinding;
use super::discovery::Discovery;

pub(crate) use tree::{ensure_path_mut, merge_into};

/// The merged configuration tree, read with the formats of the set `S`.
///
/// The set is a static choice: a file's format is found by recursing through `S`'s types,
/// and a [`Reloader`](crate::Reloader) keeps `S`, so a reload reads with the same set. By
/// default it is [`Enabled`], built from every active format feature. To pick a specific
/// format, name it: `ConfigManager<Toml>` reads TOML alone, whatever other format features a
/// dependency turns on. With a single format feature on, `ConfigManager` and
/// `ConfigManager<Toml>` are the same type.
pub struct ConfigManager<S = Enabled> {
    root: ConfigValue,
    resolvers: ResolverChain,
    /// The plan the tree was read with, in its final state; a reload runs it again.
    discovery: Discovery<S>,
    sources: Vec<PathBuf>,
    /// The config types registered at property paths, whose defaults are seeded into the
    /// tree so one path's default may reference another.
    bindings: Vec<ConfigBinding>,
    /// A `fn` marker, so the manager is `Send` and `Sync` whatever the set's types are.
    _marker: PhantomData<fn() -> S>,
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

    /// The files this manager was loaded from, in merge order. A reload searches for them
    /// again, so a [`Reloader`](crate::Reloader) reports the files of its committed tree.
    pub fn sources(&self) -> &[PathBuf] {
        &self.sources
    }

    /// The merged tree as loaded.
    pub(crate) fn root(&self) -> &ConfigValue {
        &self.root
    }

    /// The chain placeholders resolve against.
    pub(crate) fn resolvers(&self) -> &ResolverChain {
        &self.resolvers
    }
}

#[cfg(test)]
mod tests;
