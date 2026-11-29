//! The reload failure type.

use crate::ConfigError;

/// Why a reload was not staged or not committed. Nothing is published on any error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReloadError {
    /// Re-reading or re-merging the config sources failed.
    #[error("failed to re-read configuration: {0}")]
    Load(#[source] Box<ConfigError>),

    /// A changed binding failed to deserialize from the re-read tree.
    #[error("failed to re-bind '{path}' as {type_name}: {source}")]
    Bind {
        /// The binding's property path.
        path: String,
        /// The bound type's [`NAME`](crate::ConfigProperties::NAME).
        type_name: &'static str,
        /// The deserialization failure.
        #[source]
        source: Box<ConfigError>,
    },

    /// Another reload committed, or a binding was added, after this reload was staged.
    /// Stage again to reload against the current state.
    #[error("the configuration changed after this reload was staged")]
    Stale,
}
