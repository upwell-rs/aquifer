//! The type-erased record the reloader keeps for every [`Live`] handle it issued.

use std::any::Any;
use std::sync::{Arc, Weak};

use arc_swap::ArcSwap;

use super::live::{Live, Published, publish};
use crate::{ConfigError, ConfigManager, ConfigProperties, ConfigValue};

/// A deferred publish of one changed value into its [`Live`] cell.
pub(crate) type Publish = Box<dyn FnOnce() + Send + Sync>;

/// A value as staged for one binding: the candidate (or unchanged committed) value, the
/// record the next state commits, and the publish step when it changed.
pub(crate) struct StagedValue {
    pub(crate) value: Arc<dyn Any + Send + Sync>,
    pub(crate) record: Arc<dyn Any + Send + Sync>,
    pub(crate) publish: Option<Publish>,
}

/// One bound path, erased over its type so the reloader holds every binding in one list.
pub(crate) trait Binding: Send + Sync {
    fn path(&self) -> &str;

    fn type_name(&self) -> &'static str;

    /// Whether any [`Live`] handle for this binding is still alive.
    fn is_alive(&self) -> bool;

    /// Stages this binding against `root`, diffing against `committed` (its erased
    /// `Published<T>` in the base state): the committed value when the raw subtree and
    /// consumed placeholders are unchanged, otherwise a freshly deserialized value that
    /// publishes at `generation`. `None` when every handle has been dropped.
    fn stage(
        &self,
        manager: &ConfigManager,
        root: &ConfigValue,
        generation: u64,
        committed: &Arc<dyn Any + Send + Sync>,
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
        committed: &Arc<dyn Any + Send + Sync>,
    ) -> Result<Option<StagedValue>, ConfigError> {
        if !self.is_alive() {
            return Ok(None);
        }

        let current = Arc::clone(committed)
            .downcast::<Published<T>>()
            .unwrap_or_else(|_| unreachable!("a binding's record holds its own published type"));

        if manager.snapshot_matches::<T>(root, &self.path, &current.snapshot) {
            return Ok(Some(StagedValue {
                value: Arc::clone(&current.value) as Arc<dyn Any + Send + Sync>,
                record: current,
                publish: None,
            }));
        }

        let (value, snapshot) = manager.get_config_in_with_snapshot::<T>(root, &self.path)?;
        let next = Arc::new(Published {
            generation,
            value: Arc::new(value),
            snapshot,
        });
        let target = self.cell.clone();
        let published = Arc::clone(&next);

        Ok(Some(StagedValue {
            value: Arc::clone(&next.value) as Arc<dyn Any + Send + Sync>,
            record: next,
            publish: Some(Box::new(move || {
                if let Some(cell) = target.upgrade() {
                    publish(&cell, &published);
                }
            })),
        }))
    }
}
