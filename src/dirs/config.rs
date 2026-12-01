//! Configuration over [`Directories`]: the `${@<label>}` resolver and loading from the
//! config directory.

use super::{Directories, Layout};
use crate::{
    ConfigError, ConfigManager, ConfigManagerBuilder, DirectoriesResolver, FormatSet, ResolverChain,
};

impl<L: Layout> From<&Directories<L>> for DirectoriesResolver {
    fn from(directories: &Directories<L>) -> Self {
        directories.resolver()
    }
}

impl<S> ConfigManager<S> {
    /// Registers the `${@<label>}` namespace for `directories`, so values may reference them
    /// as `${@config}`, `${@data}`, `${@cache}`, `${@state}`, `${@runtime}` and `${@tmp}`
    /// (e.g. `socket = "${@runtime}/app.sock"`). The resolver is consulted after the ones
    /// already registered.
    pub fn with_directories<L: Layout>(self, directories: &Directories<L>) -> Self {
        self.with_resolver(Box::new(directories.resolver()))
    }
}

impl<S: FormatSet> ConfigManager<S> {
    /// `load_in` from the config directory of `directories`, then
    /// [`with_directories`](Self::with_directories). Kept for upwell until its adapter
    /// builds the plan.
    #[doc(hidden)]
    pub fn load_from<L: Layout>(
        directories: &Directories<L>,
        profiles: &[String],
    ) -> Result<Self, ConfigError> {
        Self::load_from_with_resolvers(directories, profiles, ResolverChain::env_default())
    }

    /// [`load_from`](Self::load_from) with `resolvers` for `UPWELL_PROFILES` and placeholders;
    /// the `${@<label>}` namespace is consulted after them.
    #[doc(hidden)]
    pub fn load_from_with_resolvers<L: Layout>(
        directories: &Directories<L>,
        profiles: &[String],
        resolvers: ResolverChain,
    ) -> Result<Self, ConfigError> {
        let manager = Self::load_in_with_resolvers(directories.config_dir(), profiles, resolvers)?;

        Ok(manager.with_directories(directories))
    }
}

impl<P, S: FormatSet> ConfigManagerBuilder<P, S> {
    /// Registers the `${@<label>}` namespace for `directories`, for the load and the manager,
    /// as [`ConfigManager::with_directories`] does. It is consulted after the resolvers
    /// already registered.
    pub fn directories<L: Layout>(self, directories: &Directories<L>) -> Self {
        self.resolver(Box::new(directories.resolver()))
    }
}

#[cfg(all(test, feature = "toml"))]
mod tests;
