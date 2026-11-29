//! The committed reloader state, swapped as a whole by every commit and binding.

use std::sync::Arc;

use super::binding::Binding;
use crate::ConfigValue;

/// One committed generation: the merged tree and the bindings published from it.
pub(crate) struct State {
    pub(crate) root: Arc<ConfigValue>,
    pub(crate) generation: u64,
    pub(crate) bindings: Vec<Arc<dyn Binding>>,
}

impl State {
    /// This state with one more binding.
    pub(crate) fn with_binding(&self, binding: Arc<dyn Binding>) -> Self {
        let mut bindings = self.bindings.clone();

        bindings.push(binding);

        Self {
            root: Arc::clone(&self.root),
            generation: self.generation,
            bindings,
        }
    }

    /// The state a commit installs: `root` at `generation`, dropping bindings whose every
    /// [`Live`](super::Live) handle is gone.
    pub(crate) fn successor(&self, root: Arc<ConfigValue>, generation: u64) -> Self {
        Self {
            root,
            generation,
            bindings: self
                .bindings
                .iter()
                .filter(|binding| binding.is_alive())
                .cloned()
                .collect(),
        }
    }
}
