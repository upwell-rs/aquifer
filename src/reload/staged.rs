//! A staged, not yet published reload.

use std::sync::Arc;

use serde::de::DeserializeOwned;

use super::binding::{Binding, Publish, StagedValue};
use super::error::ReloadError;
use super::reloader::Shared;
use super::state::{Bound, State};
use crate::managed::{ConfigManager, Discovered};
use crate::sources::Origin;
use crate::sources::engine::Failed;
#[cfg(feature = "write")]
use crate::sources::write::{Candidate, ReadOverride};
use crate::{
    ConfigError, ConfigOverlay, ConfigValue, Enabled, FormatSet, ReloadSummary, WatchHint,
};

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
pub struct StagedReload<S = Enabled> {
    shared: Arc<Shared<S>>,
    base: Arc<State>,
    root: Arc<ConfigValue>,
    sources: Arc<[Origin]>,
    watch: Arc<[WatchHint]>,
    #[cfg(feature = "write")]
    writable: Arc<[Candidate]>,
    entries: Vec<Entry>,
    changed: Vec<Changed>,
}

/// One binding's staged value.
struct Entry {
    binding: Arc<dyn Binding>,
    staged: StagedValue,
}

impl<S: FormatSet> StagedReload<S> {
    /// Re-reads the configuration and stages every binding. A failure, of the re-read or of a
    /// binding, records the run's hints as the last failed reload's.
    pub(crate) fn prepare(
        shared: Arc<Shared<S>>,
        overlay: &ConfigOverlay,
    ) -> Result<Self, ReloadError> {
        Self::prepare_with(shared, |manager| manager.reread(overlay))
    }

    /// Like [`prepare`](Self::prepare), with `staged` in place of the disk for the source whose
    /// write target is its file: an edit staged before it is written.
    #[cfg(feature = "write")]
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the edit transaction stages through it (aquifer#65)"
        )
    )]
    pub(crate) fn prepare_overriding(
        shared: Arc<Shared<S>>,
        overlay: &ConfigOverlay,
        staged: ReadOverride,
    ) -> Result<Self, ReloadError> {
        Self::prepare_with(shared, |manager| manager.reread_overriding(overlay, staged))
    }

    /// Stages what `reread` reads from the manager, against the state committed before it.
    fn prepare_with(
        shared: Arc<Shared<S>>,
        reread: impl FnOnce(&ConfigManager<S>) -> Result<Discovered, Failed>,
    ) -> Result<Self, ReloadError> {
        let base = shared.state.load_full();
        let Discovered {
            root,
            sources,
            watch,
            #[cfg(feature = "write")]
            writable,
        } = match reread(&shared.manager) {
            Ok(discovered) => discovered,
            Err(failed) => {
                shared.record_failure(failed.watch);

                return Err(ReloadError::Load(failed.error));
            }
        };
        let (entries, changed) = match stage_bindings(&shared, &base, &root) {
            Ok(staged) => staged,
            Err(error) => {
                shared.record_failure(watch);

                return Err(error);
            }
        };

        Ok(Self {
            shared,
            base,
            root: Arc::new(root),
            sources: sources.into(),
            watch: watch.into(),
            #[cfg(feature = "write")]
            writable: writable.into(),
            entries,
            changed,
        })
    }

    /// Whether committing would change nothing: the re-read tree and the origins of its layers
    /// are identical to the committed ones, and no binding changed (a binding also changes
    /// when only a placeholder it consumed now resolves differently). Watch hints are not
    /// compared: an empty commit adopts new ones without a new generation.
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.root == self.base.root && self.sources == self.base.sources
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
            .filter(|entry| entry.binding.path() == path)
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
        let (summary, publishes) = self.install()?;

        for publish in publishes {
            publish();
        }

        Ok(summary)
    }

    /// Swaps in the committed state, forgets the last failed reload's hints, and returns the
    /// publish steps still to run, so a test can interleave another reload between the two
    /// halves of a commit.
    ///
    /// Every binding's record is published, changed or not, so a commit that returns also
    /// finishes publishing the records an earlier, still-publishing commit installed.
    pub(crate) fn install(self) -> Result<(ReloadSummary, Vec<Publish>), ReloadError> {
        let shared = Arc::clone(&self.shared);
        let installed = self.swap()?;

        shared.clear_failure();

        Ok(installed)
    }

    fn swap(self) -> Result<(ReloadSummary, Vec<Publish>), ReloadError> {
        if self.is_empty() {
            let summary = self.commit_unchanged()?;

            return Ok((summary, self.into_publishes()));
        }

        let generation = self.base.generation + 1;
        let mut bindings = Vec::with_capacity(self.entries.len());
        let mut publishes = Vec::with_capacity(self.entries.len());

        for entry in self.entries {
            bindings.push(Bound {
                binding: entry.binding,
                committed: entry.staged.record,
            });
            publishes.push(entry.staged.publish);
        }

        let next = Arc::new(State {
            root: Arc::clone(&self.root),
            sources: Arc::clone(&self.sources),
            watch: Arc::clone(&self.watch),
            #[cfg(feature = "write")]
            writable: Arc::clone(&self.writable),
            generation,
            bindings,
        });
        let previous = self.shared.state.compare_and_swap(&self.base, next);

        if !Arc::ptr_eq(&previous, &self.base) {
            return Err(ReloadError::Stale);
        }

        let summary = ReloadSummary {
            generation,
            changed: self.changed.len(),
        };

        Ok((summary, publishes))
    }

    /// Whether the re-read hints, and write targets, are the committed ones.
    fn hints_unchanged(&self) -> bool {
        let unchanged = self.watch == self.base.watch;
        #[cfg(feature = "write")]
        let unchanged = unchanged && self.writable == self.base.writable;

        unchanged
    }

    fn into_publishes(self) -> Vec<Publish> {
        self.entries
            .into_iter()
            .map(|entry| entry.staged.publish)
            .collect()
    }

    /// Commits a reload that changes no value: the generation stays, and the re-read hints
    /// (and write targets) replace the committed ones when they differ, so a newly requested
    /// absent file is watched.
    fn commit_unchanged(&self) -> Result<ReloadSummary, ReloadError> {
        let current = if self.hints_unchanged() {
            self.shared.state.load()
        } else {
            let next = self.base.with_watch(Arc::clone(&self.watch));
            #[cfg(feature = "write")]
            let next = next.with_writable(Arc::clone(&self.writable));

            self.shared
                .state
                .compare_and_swap(&self.base, Arc::new(next))
        };

        if !Arc::ptr_eq(&current, &self.base) {
            return Err(ReloadError::Stale);
        }

        Ok(ReloadSummary {
            generation: self.base.generation,
            changed: 0,
        })
    }
}

/// Stages every binding of `base` against `root`: each live binding's staged value, and the
/// bindings that changed.
fn stage_bindings<S>(
    shared: &Shared<S>,
    base: &State,
    root: &ConfigValue,
) -> Result<(Vec<Entry>, Vec<Changed>), ReloadError> {
    let generation = base.generation + 1;
    let mut entries = Vec::with_capacity(base.bindings.len());
    let mut changed = Vec::new();

    for bound in &base.bindings {
        let binding = &bound.binding;
        let staged = binding
            .stage(
                shared.manager.resolvers(),
                root,
                generation,
                &bound.committed,
            )
            .map_err(|source| ReloadError::Bind {
                path: binding.path().to_string(),
                type_name: binding.type_name(),
                source,
            })?;
        let Some(staged) = staged else {
            continue;
        };

        if staged.changed {
            changed.push(Changed {
                path: binding.path().to_string(),
                type_name: binding.type_name(),
            });
        }

        entries.push(Entry {
            binding: Arc::clone(binding),
            staged,
        });
    }

    Ok((entries, changed))
}
