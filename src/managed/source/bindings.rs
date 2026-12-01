//! Config types bound at property paths, whose defaults are seeded into the tree.

use super::ConfigManager;
use super::tree::seed_defaults_into;
use crate::managed::{ConfigBinding, ConfigProperties};

impl<S> ConfigManager<S> {
    /// Binds config type `T` to `path` (the explicit, multi-path counterpart to
    /// `#[config(path = "..")]`), then re-seeds defaults. The same type may be bound at
    /// several paths.
    pub fn with_config<T: ConfigProperties>(mut self, path: impl Into<String>) -> Self {
        self.push_binding(ConfigBinding::of::<T>(path));
        self.seed_defaults();

        self
    }

    /// Adds a pre-built binding (for a framework registering types it discovered), then
    /// re-seeds.
    pub fn register_binding(&mut self, binding: ConfigBinding) {
        self.push_binding(binding);
        self.seed_defaults();
    }

    /// Pushes a binding unless an identical one (same type at the same path) is already
    /// registered, so auto-discovering a manager that `main` already auto-discovered (or
    /// re-registering an explicit binding) does not double-bind. Distinct paths of the same
    /// type are kept (the multi-path case).
    fn push_binding(&mut self, binding: ConfigBinding) {
        let duplicate = self
            .bindings
            .iter()
            .any(|existing| existing.type_id == binding.type_id && existing.path == binding.path);

        if !duplicate {
            self.bindings.push(binding);
        }
    }

    /// The config bindings registered on this manager, in registration order.
    pub fn bindings(&self) -> &[ConfigBinding] {
        &self.bindings
    }

    /// Seeds every bound type's [`DefaultSpec`] into the tree at its path, creating the path
    /// if absent.
    ///
    /// Idempotent: defaults only fill *missing* leaves, so a file value always wins and
    /// re-seeding never clobbers. Seeding parses templates into string leaves without
    /// resolving them, so it is independent of the resolver chain (the `${@dir}` namespace
    /// need not be wired yet). After seeding, a default's `${a.b.c}` reference resolves
    /// because `a.b.c`'s own default is now present in the tree.
    fn seed_defaults(&mut self) {
        seed_defaults_into(&mut self.root, &self.bindings);
    }
}
