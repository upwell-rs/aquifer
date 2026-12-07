//! The committed reloader state, swapped as a whole by every commit and binding.

use std::any::Any;
use std::sync::Arc;

use super::binding::Binding;
use crate::sources::Origin;
#[cfg(feature = "write")]
use crate::sources::write::Candidate;
use crate::{ConfigValue, WatchHint};

/// One committed generation: the merged tree, its layers' origins, what its run looked at and,
/// for every binding, the value committed from it.
pub(crate) struct State {
    pub(crate) root: Arc<ConfigValue>,
    pub(crate) sources: Arc<[Origin]>,
    /// Every hint of the committed run, deduplicated.
    pub(crate) watch: Arc<[WatchHint]>,
    /// Every write target the committed run layered, present or not, in merge order.
    #[cfg(feature = "write")]
    pub(crate) writable: Arc<[Candidate]>,
    pub(crate) generation: u64,
    pub(crate) bindings: Vec<Bound>,
}

/// A binding and its value as committed in one [`State`].
///
/// Reloads diff against this record, never against the [`Live`](super::Live) cell, which
/// lags the state while a commit is still publishing.
#[derive(Clone)]
pub(crate) struct Bound {
    pub(crate) binding: Arc<dyn Binding>,
    /// The binding's erased `Published<T>`.
    pub(crate) committed: Arc<dyn Any + Send + Sync>,
}

impl State {
    /// This state with the hints of a reload that changed nothing else.
    pub(crate) fn with_watch(&self, watch: Arc<[WatchHint]>) -> Self {
        Self {
            root: Arc::clone(&self.root),
            sources: Arc::clone(&self.sources),
            watch,
            #[cfg(feature = "write")]
            writable: Arc::clone(&self.writable),
            generation: self.generation,
            bindings: self.bindings.clone(),
        }
    }

    /// This state with the write targets of a reload that changed nothing else.
    #[cfg(feature = "write")]
    pub(crate) fn with_writable(self, writable: Arc<[Candidate]>) -> Self {
        Self { writable, ..self }
    }

    /// This state with one more binding, dropping bindings whose every handle is gone.
    pub(crate) fn with_binding(&self, bound: Bound) -> Self {
        let mut bindings: Vec<Bound> = self
            .bindings
            .iter()
            .filter(|existing| existing.binding.is_alive())
            .cloned()
            .collect();

        bindings.push(bound);

        Self {
            root: Arc::clone(&self.root),
            sources: Arc::clone(&self.sources),
            watch: Arc::clone(&self.watch),
            #[cfg(feature = "write")]
            writable: Arc::clone(&self.writable),
            generation: self.generation,
            bindings,
        }
    }
}
