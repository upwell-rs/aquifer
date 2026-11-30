//! Config types that declare their own property path, and the path-free APIs that read it.

use super::{ConfigBinding, ConfigError, ConfigManager, ConfigProperties};
use crate::{FormatSet, Live, Reloader};

/// A config type with a declared default property path.
///
/// `#[derive(Config)]` implements it only when the type carries `#[config(path = "..")]`, so
/// the `*_declared` APIs reject a type without one at compile time.
#[diagnostic::on_unimplemented(
    message = "`{Self}` declares no config path",
    label = "`{Self}` has no default path",
    note = "add `#[config(path = \"..\")]` to its `#[derive(Config)]`, or pass a path to the path-taking API"
)]
pub trait ConfigPath: ConfigProperties {
    /// The property path the type is read from by default, such as `app.server`.
    const PATH: &'static str;
}

impl ConfigBinding {
    /// Builds a binding for type `T` at its declared [`PATH`](ConfigPath::PATH).
    pub fn declared<T: ConfigPath>() -> Self {
        Self::of::<T>(T::PATH)
    }
}

impl<S> ConfigManager<S> {
    /// Reads `T` from its declared [`PATH`](ConfigPath::PATH), like
    /// [`get_config`](Self::get_config) at that path.
    pub fn get_declared<T: ConfigPath>(&self) -> Result<T, ConfigError> {
        self.get_config::<T>(T::PATH)
    }

    /// Binds `T` at its declared [`PATH`](ConfigPath::PATH), like
    /// [`with_config`](Self::with_config) at that path.
    pub fn with_declared<T: ConfigPath>(self) -> Self {
        self.with_config::<T>(T::PATH)
    }
}

impl<S: FormatSet> Reloader<S> {
    /// Binds `T` at its declared [`PATH`](ConfigPath::PATH), like [`bind`](Self::bind) at
    /// that path.
    pub fn bind_declared<T: ConfigPath>(&self) -> Result<Live<T>, ConfigError> {
        self.bind::<T>(T::PATH)
    }
}

#[cfg(all(test, feature = "toml"))]
mod tests;
