//! `zeroize` support for [`Secret<T>`]: wipe a secret explicitly, or on drop by binding it as
//! `Secret<Zeroizing<T>>`.
//!
//! These are trait impls only. `Secret<T>` has no `Drop` of its own, with or without the
//! feature, so turning the feature on changes nothing for existing code.

use ::zeroize::{Zeroize, ZeroizeOnDrop};

use super::Secret;

/// Wipes the value in place, for a secret you want to clear before it goes out of scope.
impl<T: Zeroize> Zeroize for Secret<T> {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

/// A secret whose value wipes itself on drop, such as `Secret<Zeroizing<String>>`, does too.
impl<T: ZeroizeOnDrop> ZeroizeOnDrop for Secret<T> {}
