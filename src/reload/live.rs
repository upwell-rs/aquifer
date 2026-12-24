//! The typed live handle a binding publishes into.

use crate::managed::ConfigSnapshot;

/// A live, typed view of one bound config path.
///
/// Cloning is cheap and every clone observes the same value. [`get`](Self::get) is a
/// lock-free load, a guard that dereferences to the value published by the latest committed
/// reload; [`snapshot`](Self::snapshot) returns an owned `Arc<T>` of it, for a value held for
/// long or across an `.await`.
///
/// Each read is atomic on its own and a handle never moves backwards. Once a commit (or a
/// [`Reloader::reload`](super::Reloader::reload)) returns, every handle shows at least that
/// commit's values, including values an earlier commit installed but had not yet published.
/// Two separate reads, of two handles or of a handle and
/// [`Reloader::get`](super::Reloader::get), can still fall on either side of a concurrent
/// commit.
///
/// This is [`upwell_live::Live`], carrying the config snapshot each record was built from.
pub type Live<T> = upwell_live::Live<T, ConfigSnapshot>;

/// One published value with the generation and dependency snapshot it came from.
pub(crate) type Published<T> = upwell_live::Published<T, ConfigSnapshot>;

/// The write half of a binding's cell.
pub(crate) type Publisher<T> = upwell_live::Publisher<T, ConfigSnapshot>;

/// The weak write half a binding holds, so a dropped handle stops being reloaded.
pub(crate) type WeakPublisher<T> = upwell_live::WeakPublisher<T, ConfigSnapshot>;
