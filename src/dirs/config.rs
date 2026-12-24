//! Configuration over [`Directories`]: the `${@<label>}` resolver on a manager and its
//! builder.

use super::{Directories, Layout};
use crate::{ConfigFormats, ConfigManager, ConfigManagerBuilder, DirectoriesResolver};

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

impl<P, S: ConfigFormats> ConfigManagerBuilder<P, S> {
    /// Registers the `${@<label>}` namespace for `directories`, for the load and the manager,
    /// as [`ConfigManager::with_directories`] does. It is consulted after the resolvers
    /// already registered.
    pub fn directories<L: Layout>(self, directories: &Directories<L>) -> Self {
        self.resolver(Box::new(directories.resolver()))
    }
}

#[cfg(all(test, feature = "toml"))]
mod tests;
