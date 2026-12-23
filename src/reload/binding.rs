//! The type-erased record the reloader keeps for every [`Live`] handle it issued.

use std::any::Any;
use std::sync::Arc;

use super::live::{Published, WeakPublisher};
use crate::managed::{config_with_snapshot, snapshot_matches};
#[cfg(feature = "write")]
use crate::schema::{ValueSchema, config_value_schema};
use crate::{Config, ConfigError, ConfigValue, ResolverChain};

/// A deferred publish of one committed record into its [`Live`] cell.
pub(crate) type Publish = Box<dyn FnOnce() + Send + Sync>;

/// A value as staged for one binding: the candidate (or unchanged committed) value, the
/// record the next state commits, and the step that publishes that record.
///
/// An unchanged binding still publishes: its record may come from an earlier commit that
/// swapped the state but had not yet published, and the generation guard makes the publish
/// a no-op when the cell is already current.
pub(crate) struct StagedValue {
    pub(crate) value: Arc<dyn Any + Send + Sync>,
    pub(crate) record: Arc<dyn Any + Send + Sync>,
    pub(crate) changed: bool,
    pub(crate) publish: Publish,
}

/// One bound path, erased over its type so the reloader holds every binding in one list.
///
/// Staging needs only the resolver chain, not the manager, so a binding is independent of the
/// reloader's format set.
pub(crate) trait Binding: Send + Sync {
    fn path(&self) -> &str;

    fn type_name(&self) -> &'static str;

    /// Whether any [`Live`] handle for this binding is still alive.
    fn is_alive(&self) -> bool;

    /// The bound type's declared shape, whose secret fields an edit must not write.
    #[cfg(feature = "write")]
    fn describe(&self) -> ValueSchema;

    /// Stages this binding against `root`, diffing against `committed` (its erased
    /// `Published<T>` in the base state): the committed value when the raw subtree and
    /// consumed placeholders are unchanged, otherwise a freshly deserialized value, checked
    /// against the base `defaults`, that publishes at `generation`. `None` when every handle
    /// has been dropped.
    fn stage(
        &self,
        resolvers: &ResolverChain,
        defaults: Option<&ConfigValue>,
        root: &ConfigValue,
        generation: u64,
        committed: &Arc<dyn Any + Send + Sync>,
    ) -> Result<Option<StagedValue>, ConfigError>;
}

/// The [`Binding`] behind a [`Live<T>`]. Holds the cell weakly so a dropped handle stops
/// being reloaded.
pub(crate) struct TypedBinding<T> {
    path: String,
    cell: WeakPublisher<T>,
}

impl<T> TypedBinding<T> {
    pub(crate) fn new(path: &str, cell: WeakPublisher<T>) -> Self {
        Self {
            path: path.to_string(),
            cell,
        }
    }
}

impl<T: Config> Binding for TypedBinding<T> {
    fn path(&self) -> &str {
        &self.path
    }

    fn type_name(&self) -> &'static str {
        T::NAME
    }

    fn is_alive(&self) -> bool {
        self.cell.is_alive()
    }

    #[cfg(feature = "write")]
    fn describe(&self) -> ValueSchema {
        config_value_schema::<T>()
    }

    fn stage(
        &self,
        resolvers: &ResolverChain,
        defaults: Option<&ConfigValue>,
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

        if snapshot_matches::<T>(resolvers, root, &self.path, current.meta()) {
            return Ok(Some(self.staged(current, false)));
        }

        let (value, snapshot) = config_with_snapshot::<T>(resolvers, defaults, root, &self.path)?;
        let next = Arc::new(Published::new(generation, Arc::new(value), snapshot));

        Ok(Some(self.staged(next, true)))
    }
}

impl<T: Config> TypedBinding<T> {
    /// Stages `record` with the step that publishes it into this binding's cell.
    ///
    /// The step ignores whether the cell stored the record: one older than the cell's
    /// generation is dropped on purpose.
    fn staged(&self, record: Arc<Published<T>>, changed: bool) -> StagedValue {
        let target = self.cell.clone();
        let published = Arc::clone(&record);

        StagedValue {
            value: Arc::clone(record.value()) as Arc<dyn Any + Send + Sync>,
            record,
            changed,
            publish: Box::new(move || {
                if let Some(publisher) = target.upgrade() {
                    let _stored = publisher.publish(published);
                }
            }),
        }
    }
}
