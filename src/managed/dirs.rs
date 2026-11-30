//! The `${@<label>}` directory namespace resolver.
//!
//! Turns plain `(label, path)` pairs into a [`Resolver`](crate::Resolver), so a config value
//! like `"${@runtime}/app.sock"` resolves against the application's directories. Where the
//! directories are is decided elsewhere (aquifer#20); this resolver only answers lookups.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::{ProviderError, Resolver};

/// A [`Resolver`](crate::Resolver) backing the `@` directory namespace.
///
/// Answers a placeholder keyed `@<label>` (conventionally `@config`, `@data`, `@cache`,
/// `@state`, `@runtime` and `@tmp`) with the path registered for that label. Register it with
/// [`ConfigManager::with_resolver`](crate::ConfigManager::with_resolver).
pub struct DirectoriesResolver {
    entries: HashMap<String, PathBuf>,
}

impl DirectoriesResolver {
    /// Builds a resolver from `(label, path)` pairs; a later pair replaces an earlier one
    /// with the same label.
    pub fn from_entries<L, P>(entries: impl IntoIterator<Item = (L, P)>) -> Self
    where
        L: Into<String>,
        P: Into<PathBuf>,
    {
        Self {
            entries: entries
                .into_iter()
                .map(|(label, path)| (label.into(), path.into()))
                .collect(),
        }
    }
}

impl Resolver for DirectoriesResolver {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        let Some(label) = key.strip_prefix('@') else {
            return Ok(None);
        };

        let Some(path) = self.entries.get(label) else {
            return Ok(None);
        };

        Ok(Some(Cow::Owned(path.to_string_lossy().into_owned())))
    }
}
