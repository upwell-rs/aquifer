//! The reloader: binding typed handles and staging reloads over a shared state.

use std::sync::Arc;

use arc_swap::ArcSwap;

use super::binding::TypedBinding;
#[cfg(feature = "write")]
use super::edit::EditLock;
use super::error::ReloadError;
use super::live::{Live, Published, Publisher};
use super::staged::StagedReload;
use super::state::{Bound, State};
use crate::managed::config_with_snapshot;
use crate::sources::Origin;
use crate::{
    Codec, Config, ConfigError, ConfigFormats, ConfigManager, ConfigOverlay, Enabled, ReloadCause,
    ReloadSummary, ReloadTarget, WatchHint,
};

/// Reloads a loaded configuration and publishes changed values into typed [`Live`] handles.
///
/// It keeps the manager's format set `S`, so a reload reads with the formats the manager
/// was loaded with. `S` defaults to [`Enabled`](crate::Enabled), built from every active
/// format feature; name a format, as in `Reloader<Toml>`, to pick a specific one. Cheap to
/// clone; every clone drives the same state. See the [module docs](super).
pub struct Reloader<S = Enabled> {
    pub(super) shared: Arc<Shared<S>>,
}

/// What every clone of a [`Reloader`] and every [`StagedReload`] shares.
pub(crate) struct Shared<S> {
    pub(crate) manager: ConfigManager<S>,
    pub(crate) state: ArcSwap<State>,
    /// The hints of the last failed reload, watched beside the committed ones until a reload
    /// commits. Never part of the committed state.
    failed: ArcSwap<Vec<WatchHint>>,
    /// Serializes edits of the configuration's files.
    #[cfg(feature = "write")]
    pub(crate) edit_lock: Arc<EditLock>,
}

impl<S> Clone for Reloader<S> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<S> Shared<S> {
    /// Records the hints of a reload that failed.
    pub(crate) fn record_failure(&self, watch: Vec<WatchHint>) {
        self.failed.store(Arc::new(watch));
    }

    /// Forgets the last failed reload's hints, once a reload committed.
    pub(crate) fn clear_failure(&self) {
        self.failed.store(Arc::new(Vec::new()));
    }
}

impl<S: ConfigFormats> Reloader<S> {
    /// Takes over a loaded manager. Its merged tree becomes generation `0`.
    pub fn new(manager: ConfigManager<S>) -> Self {
        let state = State {
            root: Arc::new(manager.root().clone()),
            sources: manager.sources().into(),
            watch: manager.watch_hints().into(),
            #[cfg(feature = "write")]
            writable: manager.write_candidates().into(),
            generation: 0,
            bindings: Vec::new(),
        };

        Self {
            shared: Arc::new(Shared {
                manager,
                state: ArcSwap::from_pointee(state),
                failed: ArcSwap::from_pointee(Vec::new()),
                #[cfg(feature = "write")]
                edit_lock: Arc::default(),
            }),
        }
    }

    /// Decodes `T` from `path` of the committed tree (filling its defaults) and returns
    /// a handle that every later commit updates when the value changes.
    ///
    /// Fails like [`ConfigManager::get_config`]. A binding added while a reload is staged
    /// makes that reload's commit fail with [`ReloadError::Stale`].
    pub fn bind<T: Config>(&self, path: &str) -> Result<Live<T>, ConfigError> {
        loop {
            let current = self.shared.state.load_full();
            let manager = &self.shared.manager;
            let (value, snapshot) = config_with_snapshot::<T>(
                manager.resolvers(),
                manager.base_tree(),
                &current.root,
                path,
            )?;
            let record = Published::new(current.generation, Arc::new(value), snapshot);
            let publisher = Publisher::from_published(record);
            let live = publisher.reader();
            let bound = Bound {
                binding: Arc::new(TypedBinding::new(path, publisher.downgrade())),
                committed: live.current(),
            };
            let next = Arc::new(current.with_binding(bound));
            let previous = self.shared.state.compare_and_swap(&current, next);

            if Arc::ptr_eq(&previous, &current) {
                return Ok(live);
            }
        }
    }

    /// Stages a reload: reads the configuration again the way it was loaded (repeating the
    /// file search with the profile selection frozen at load), diffs every binding and
    /// deserializes the changed ones. Nothing is published until
    /// [`StagedReload::commit`].
    pub fn stage(&self) -> Result<StagedReload<S>, ReloadError> {
        self.stage_with(&ConfigOverlay::default())
    }

    /// Like [`stage`](Self::stage), with `overlay` merged above every re-read source.
    pub fn stage_with(&self, overlay: &ConfigOverlay) -> Result<StagedReload<S>, ReloadError> {
        StagedReload::prepare(Arc::clone(&self.shared), overlay)
    }

    /// Stages and commits in one step, for applications with no validation between the two.
    ///
    /// A commit that went [`Stale`](ReloadError::Stale) because another reload or binding
    /// got in first is staged again, so this never returns `Stale`.
    pub fn reload(&self) -> Result<ReloadSummary, ReloadError> {
        loop {
            match self.stage()?.commit() {
                Err(ReloadError::Stale) => continue,
                outcome => return outcome,
            }
        }
    }

    /// The number of committed reloads that changed the tree or a binding.
    pub fn generation(&self) -> u64 {
        self.shared.state.load().generation
    }

    /// Decodes `T` from `path` of the committed tree, like [`ConfigManager::get`].
    pub fn get<T: Codec>(&self, path: &str) -> Result<T, ConfigError> {
        let state = self.shared.state.load();

        self.shared.manager.get_in(&state.root, path)
    }

    /// Where each layer of the committed tree came from, in merge order. A reload runs the
    /// plan again, so this follows the commits: a profile file created after load appears
    /// once a reload that read it commits.
    pub fn sources(&self) -> Vec<Origin> {
        self.shared.state.load().sources.to_vec()
    }

    /// What a watcher should observe so that a change triggers a reload: every hint of the
    /// committed run (each source it requested, present or not, and what its plan watched),
    /// then those of the last failed reload that are not among them. A failed reload's hints
    /// stay until a reload commits, so creating the file it missed triggers the next reload.
    pub fn watch_hints(&self) -> Vec<WatchHint> {
        let mut hints = self.shared.state.load().watch.to_vec();

        for hint in self.shared.failed.load().iter() {
            if !hints.contains(hint) {
                hints.push(hint.clone());
            }
        }

        hints
    }
}

impl<S: ConfigFormats> ReloadTarget for Reloader<S> {
    type Error = ReloadError;

    fn watch_hints(&self) -> Vec<WatchHint> {
        Reloader::watch_hints(self)
    }

    fn trigger_reload(&self, _cause: ReloadCause) -> Result<ReloadSummary, ReloadError> {
        self.reload()
    }
}

#[cfg(test)]
mod tests;
#[cfg(feature = "write")]
mod write;
