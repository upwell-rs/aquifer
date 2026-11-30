//! Configuration over [`Directories`]: the `${@<label>}` resolver and loading from the
//! config directory.

use super::{Directories, Layout};
use crate::{ConfigError, ConfigManager, DirectoriesResolver, FormatSet, ResolverChain};

impl<L: Layout> From<&Directories<L>> for DirectoriesResolver {
    fn from(directories: &Directories<L>) -> Self {
        directories.resolver()
    }
}

impl<F> ConfigManager<F> {
    /// Registers the `${@<label>}` namespace for `directories`, so values may reference them
    /// as `${@config}`, `${@data}`, `${@cache}`, `${@state}`, `${@runtime}` and `${@tmp}`
    /// (e.g. `socket = "${@runtime}/app.sock"`). The resolver is consulted after the ones
    /// already registered.
    pub fn with_directories<L: Layout>(self, directories: &Directories<L>) -> Self {
        self.with_resolver(Box::new(directories.resolver()))
    }
}

impl<F: FormatSet> ConfigManager<F> {
    /// Loads config from the config directory of `directories`, exactly as
    /// [`load_in`](Self::load_in) loads from a directory, then registers the
    /// `${@<label>}` namespace with [`with_directories`](Self::with_directories).
    pub fn load_from<L: Layout>(
        directories: &Directories<L>,
        profiles: &[String],
    ) -> Result<Self, ConfigError> {
        Self::load_from_with_resolvers(directories, profiles, ResolverChain::env_default())
    }

    /// Like [`load_from`](Self::load_from), but with an explicit resolver chain for
    /// `UPWELL_PROFILES` and placeholder substitution; the `${@<label>}` namespace is
    /// consulted after it.
    pub fn load_from_with_resolvers<L: Layout>(
        directories: &Directories<L>,
        profiles: &[String],
        resolvers: ResolverChain,
    ) -> Result<Self, ConfigError> {
        let manager = Self::load_in_with_resolvers(directories.config_dir(), profiles, resolvers)?;

        Ok(manager.with_directories(directories))
    }
}

#[cfg(all(test, feature = "toml"))]
mod tests;
