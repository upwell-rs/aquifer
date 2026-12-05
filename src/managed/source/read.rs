//! Reading typed values and raw condition inputs out of the tree.

use serde::de::DeserializeOwned;
use tracing::{instrument, trace};

use super::ConfigManager;
use crate::condition::ResolvedConfig;
use crate::managed::snapshot::config_with_snapshot;
use crate::managed::{ConfigError, ConfigErrorKind, ConfigProperties};
use crate::{ConfigValue, from_value_in};

impl<S> ConfigManager<S> {
    /// Deserializes the subtree at `path` into `T`, resolving `${...}` placeholders
    /// against the configured resolver chain and other config paths. The plain read for
    /// any `Deserialize` type; [`get_config`](Self::get_config) also fills defaults.
    #[instrument(target = "aquifer", level = "debug", skip(self))]
    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ConfigError> {
        self.get_in(&self.root, path)
    }

    /// [`get`](Self::get) against an explicit base tree rather than the manager's current
    /// `root`, so a reloader can read a candidate or committed tree it owns.
    pub(crate) fn get_in<T: DeserializeOwned>(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<T, ConfigError> {
        let subtree = base
            .get_path(path)
            .ok_or_else(|| ConfigErrorKind::MissingPath {
                path: path.to_string(),
            })?;

        // Deserialize the subtree, but resolve placeholders against the full tree so
        // absolute property-path references (`${app.server.port}`) still resolve.
        let value = from_value_in(base, subtree, &self.resolvers).map_err(|source| {
            ConfigErrorKind::Substitution {
                path: path.to_string(),
                source,
            }
        })?;

        trace!(target: "aquifer", "config subtree deserialized");

        Ok(value)
    }

    /// Renders the subtree at `path` for a component condition's raw `resolve` read,
    /// or `None` when the path is absent.
    pub fn resolve_raw(&self, path: &str) -> Result<Option<ResolvedConfig>, ConfigError> {
        self.resolve_raw_in(&self.root, path)
    }

    /// [`resolve_raw`](Self::resolve_raw) against an explicit base tree, so a reload can
    /// resolve raw condition inputs from its candidate tree before adopting it.
    pub(crate) fn resolve_raw_in(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<Option<ResolvedConfig>, ConfigError> {
        ResolvedConfig::render(base, path, &self.resolvers).map_err(|source| {
            ConfigErrorKind::Substitution {
                path: path.to_string(),
                source,
            }
            .into()
        })
    }

    /// Like [`get`](Self::get), but for a [`ConfigProperties`] type: its `#[default = ".."]`
    /// field defaults are merged *under* the file values before deserializing, so a missing
    /// field falls back to its (possibly templated) default and resolves through the normal
    /// `${...}` pipeline.
    ///
    /// When the `path` subtree is absent, deserialization proceeds from an empty table so a
    /// fully-defaulted or all-`Option` type still materializes. A default-free type that
    /// cannot be built from nothing yields a [`MissingPath`](ConfigErrorKind::MissingPath) error,
    /// matching [`get`](Self::get).
    #[instrument(target = "aquifer", level = "debug", skip(self))]
    pub fn get_config<T: ConfigProperties>(&self, path: &str) -> Result<T, ConfigError> {
        self.get_config_in::<T>(&self.root, path)
    }

    /// [`get_config`](Self::get_config) against an explicit base tree rather than the
    /// manager's current `root`. The reload path uses this to deserialize a binding
    /// from a freshly re-read tree without first adopting it.
    pub(crate) fn get_config_in<T: ConfigProperties>(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<T, ConfigError> {
        config_with_snapshot::<T>(&self.resolvers, base, path).map(|(value, _)| value)
    }
}
