//! The committed reloader state, swapped as a whole by every commit and binding.

use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;

use super::binding::Binding;
use crate::ConfigValue;

/// One committed generation: the merged tree, the files it was read from and, for every
/// binding, the value committed from it.
pub(crate) struct State {
    pub(crate) root: Arc<ConfigValue>,
    pub(crate) sources: Arc<[PathBuf]>,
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
            generation: self.generation,
            bindings,
        }
    }
}
