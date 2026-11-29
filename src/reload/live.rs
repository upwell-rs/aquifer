//! The typed live handle a binding publishes into.

use std::fmt;
use std::sync::{Arc, Weak};

use arc_swap::ArcSwap;

use crate::managed::ConfigSnapshot;

/// A live, typed view of one bound config path.
///
/// Cloning is cheap and every clone observes the same value. [`get`](Self::get) is a
/// lock-free load that returns the value published by the latest committed reload.
///
/// Each read is atomic on its own, and once [`StagedReload::commit`](super::StagedReload::commit)
/// returns every handle shows that commit's values. While a commit is still publishing, two
/// reads (of two handles, or of a handle and [`Reloader::get`](super::Reloader::get)) can come
/// from adjacent generations; compare [`generation`](Self::generation) when a consistent pair
/// matters.
pub struct Live<T> {
    cell: Arc<ArcSwap<Published<T>>>,
}

/// One published value with the generation and dependency snapshot it came from.
pub(crate) struct Published<T> {
    pub(crate) generation: u64,
    pub(crate) value: Arc<T>,
    pub(crate) snapshot: ConfigSnapshot,
}

impl<T> Live<T> {
    pub(crate) fn new(value: T, snapshot: ConfigSnapshot, generation: u64) -> Self {
        let published = Published {
            generation,
            value: Arc::new(value),
            snapshot,
        };

        Self {
            cell: Arc::new(ArcSwap::from_pointee(published)),
        }
    }

    /// The current value.
    pub fn get(&self) -> Arc<T> {
        Arc::clone(&self.cell.load().value)
    }

    /// The reload generation the current value was published at (`0` for the initial
    /// load).
    pub fn generation(&self) -> u64 {
        self.cell.load().generation
    }

    /// The current published record.
    pub(crate) fn current(&self) -> Arc<Published<T>> {
        self.cell.load_full()
    }

    pub(crate) fn downgrade(&self) -> Weak<ArcSwap<Published<T>>> {
        Arc::downgrade(&self.cell)
    }
}

impl<T> Clone for Live<T> {
    fn clone(&self) -> Self {
        Self {
            cell: Arc::clone(&self.cell),
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for Live<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let current = self.cell.load();

        formatter
            .debug_struct("Live")
            .field("generation", &current.generation)
            .field("value", &current.value)
            .finish()
    }
}

/// Publishes `next` into `cell` unless the cell already holds a newer generation, so a
/// commit that finishes publishing late never overwrites a later commit's value.
pub(crate) fn publish<T>(cell: &ArcSwap<Published<T>>, next: &Arc<Published<T>>) {
    cell.rcu(|current| {
        if current.generation < next.generation {
            Arc::clone(next)
        } else {
            Arc::clone(current)
        }
    });
}
