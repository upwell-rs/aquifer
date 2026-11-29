//! The type-erased record the reloader keeps for every [`Live`] handle it issued.

use std::any::Any;
use std::sync::{Arc, Weak};

use arc_swap::ArcSwap;

use super::live::{Live, Published, publish};
use crate::{ConfigError, ConfigManager, ConfigProperties, ConfigValue};

/// A value as staged for one binding: the candidate (or unchanged current) value, and the
/// publish step when it changed.
pub(crate) struct StagedValue {
    pub(crate) value: Arc<dyn Any + Send + Sync>,
    pub(crate) publish: Option<Box<dyn FnOnce() + Send + Sync>>,
}

/// One bound path, erased over its type so the reloader holds every binding in one list.
pub(crate) trait Binding: Send + Sync {
    fn path(&self) -> &str;

    fn type_name(&self) -> &'static str;

    /// Whether any [`Live`] handle for this binding is still alive.
    fn is_alive(&self) -> bool;

    /// Stages this binding against `root`: the current value when its raw subtree and
    /// consumed placeholders are unchanged, otherwise a freshly deserialized value that
    /// publishes at `generation`. `None` when every handle has been dropped.
    fn stage(
        &self,
        manager: &ConfigManager,
        root: &ConfigValue,
        generation: u64,
    ) -> Result<Option<StagedValue>, ConfigError>;
}

/// The [`Binding`] behind a [`Live<T>`]. Holds the cell weakly so a dropped handle stops
/// being reloaded.
pub(crate) struct TypedBinding<T> {
    path: String,
    cell: Weak<ArcSwap<Published<T>>>,
}

impl<T> TypedBinding<T> {
    pub(crate) fn new(path: &str, live: &Live<T>) -> Self {
        Self {
            path: path.to_string(),
            cell: live.downgrade(),
        }
    }
}

impl<T: ConfigProperties> Binding for TypedBinding<T> {
    fn path(&self) -> &str {
        &self.path
    }

    fn type_name(&self) -> &'static str {
        T::NAME
    }

    fn is_alive(&self) -> bool {
        self.cell.strong_count() > 0
    }

    fn stage(
        &self,
        manager: &ConfigManager,
        root: &ConfigValue,
        generation: u64,
    ) -> Result<Option<StagedValue>, ConfigError> {
        let Some(cell) = self.cell.upgrade() else {
            return Ok(None);
        };
        let current = cell.load_full();

        if manager.snapshot_matches(root, &self.path, &current.snapshot) {
            return Ok(Some(StagedValue {
                value: Arc::clone(&current.value) as Arc<dyn Any + Send + Sync>,
                publish: None,
            }));
        }

        let (value, snapshot) = manager.get_config_in_with_snapshot::<T>(root, &self.path)?;
        let next = Arc::new(Published {
            generation,
            value: Arc::new(value),
            snapshot,
        });
        let staged = Arc::clone(&next.value) as Arc<dyn Any + Send + Sync>;
        let target = Arc::downgrade(&cell);

        Ok(Some(StagedValue {
            value: staged,
            publish: Some(Box::new(move || {
                if let Some(cell) = target.upgrade() {
                    publish(&cell, &next);
                }
            })),
        }))
    }
}
