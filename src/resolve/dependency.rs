//! What a deserialization pass remembers about each placeholder it resolved: the placeholder
//! and a keyed hash of its value, never the value.

use std::hash::{BuildHasher, RandomState};
use std::sync::OnceLock;

use crate::value::Placeholder;

/// One placeholder result observed by the exact typed deserialization pass that produced a
/// config value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResolvedDependency {
    pub(crate) placeholder: Placeholder,
    pub(crate) fingerprint: Fingerprint,
}

impl ResolvedDependency {
    pub(crate) fn new(placeholder: &Placeholder, value: &str) -> Self {
        Self {
            placeholder: placeholder.clone(),
            fingerprint: Fingerprint::of(value),
        }
    }

    /// Whether `value`, the placeholder resolved again, is the value this pass observed.
    pub(crate) fn matches(&self, value: &str) -> bool {
        Fingerprint::of(value) == self.fingerprint
    }
}

/// A keyed 64-bit hash of a resolved value, so a reload can tell whether a placeholder now
/// resolves differently without keeping a plaintext copy of what it resolved to.
///
/// This is change detection, not cryptographic protection. The key is random and generated
/// once per process (std's [`RandomState`], SipHash), so the hash cannot be compared across
/// processes or precomputed offline. But a 64-bit hash of a low-entropy value, such as a
/// short PIN, can be brute-forced by anyone who can read this process's memory and call the
/// hasher, and two different values collide with a probability of about 2⁻⁶⁴, in which case
/// a change goes unnoticed until the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fingerprint(u64);

impl Fingerprint {
    pub(crate) fn of(value: &str) -> Self {
        static KEY: OnceLock<RandomState> = OnceLock::new();

        Self(KEY.get_or_init(RandomState::new).hash_one(value))
    }
}

#[cfg(test)]
mod tests;
