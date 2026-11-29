//! A staged, not yet published reload.

use std::sync::Arc;

use serde::de::DeserializeOwned;

use super::binding::StagedValue;
use super::error::ReloadError;
use super::reloader::Shared;
use super::state::State;
use crate::{ConfigError, ConfigOverlay, ConfigValue, ReloadSummary};

/// A binding whose value a staged reload changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// The binding's property path.
    pub path: String,
    /// The bound type's [`NAME`](crate::ConfigProperties::NAME).
    pub type_name: &'static str,
}

/// A re-read tree and the values it would publish. Inert until [`commit`](Self::commit);
/// dropping it abandons the reload.
#[must_use = "a staged reload publishes nothing until it is committed"]
pub struct StagedReload {
    shared: Arc<Shared>,
    base: Arc<State>,
    root: Arc<ConfigValue>,
    entries: Vec<Entry>,
    changed: Vec<Changed>,
}

/// One binding's staged value, keyed by its path.
struct Entry {
    path: String,
    staged: StagedValue,
}

impl StagedReload {
    pub(crate) fn prepare(
        shared: Arc<Shared>,
        overlay: &ConfigOverlay,
    ) -> Result<Self, ReloadError> {
        let base = shared.state.load_full();
        let root = shared
            .manager
            .reread(overlay)
            .map_err(|error| ReloadError::Load(Box::new(error)))?;
        let generation = base.generation + 1;
        let mut entries = Vec::with_capacity(base.bindings.len());
        let mut changed = Vec::new();

        for binding in &base.bindings {
            let staged = binding
                .stage(&shared.manager, &root, generation)
                .map_err(|source| ReloadError::Bind {
                    path: binding.path().to_string(),
                    type_name: binding.type_name(),
                    source: Box::new(source),
                })?;
            let Some(staged) = staged else {
                continue;
            };

            if staged.publish.is_some() {
                changed.push(Changed {
                    path: binding.path().to_string(),
                    type_name: binding.type_name(),
                });
            }

            entries.push(Entry {
                path: binding.path().to_string(),
                staged,
            });
        }

        Ok(Self {
            shared,
            base,
            root: Arc::new(root),
            entries,
            changed,
        })
    }

    /// Whether the re-read tree is identical to the committed one, so committing would
    /// change nothing.
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.root == self.base.root
    }

    /// The bindings whose values this reload changes, in binding order.
    pub fn changed(&self) -> &[Changed] {
        &self.changed
    }

    /// The value the binding of `T` at `path` would hold after commit: the new value when
    /// it changed, else the current one. `None` when no live binding of `T` is at `path`.
    pub fn value<T: Send + Sync + 'static>(&self, path: &str) -> Option<Arc<T>> {
        self.entries
            .iter()
            .filter(|entry| entry.path == path)
            .find_map(|entry| Arc::clone(&entry.staged.value).downcast::<T>().ok())
    }

    /// Deserializes `T` from `path` of the re-read tree, like
    /// [`ConfigManager::get`](crate::ConfigManager::get).
    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ConfigError> {
        self.shared.manager.get_in(&self.root, path)
    }

    /// Publishes the re-read tree and every changed value.
    ///
    /// Fails with [`ReloadError::Stale`], publishing nothing, when another reload committed
    /// or a binding was added since this reload was staged. An empty reload commits nothing
    /// and keeps the current generation.
    pub fn commit(self) -> Result<ReloadSummary, ReloadError> {
        if self.is_empty() {
            return self.commit_unchanged();
        }

        let generation = self.base.generation + 1;
        let next = Arc::new(self.base.successor(Arc::clone(&self.root), generation));
        let previous = self.shared.state.compare_and_swap(&self.base, next);

        if !Arc::ptr_eq(&previous, &self.base) {
            return Err(ReloadError::Stale);
        }

        for entry in self.entries {
            if let Some(publish) = entry.staged.publish {
                publish();
            }
        }

        Ok(ReloadSummary {
            generation,
            changed: self.changed.len(),
        })
    }

    fn commit_unchanged(&self) -> Result<ReloadSummary, ReloadError> {
        if !Arc::ptr_eq(&self.shared.state.load(), &self.base) {
            return Err(ReloadError::Stale);
        }

        Ok(ReloadSummary {
            generation: self.base.generation,
            changed: 0,
        })
    }
}
