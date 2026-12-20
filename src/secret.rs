//! [`Secret<T>`]: a config value that never prints itself.
//!
//! The type is [`upwell_secret::Secret`], re-exported here; this module holds aquifer's own
//! impls for it.

pub use upwell_secret::Secret;

use crate::schema::{DescribedValue, ValueSchema};

/// A secret has the shape of its value; the field holding it is marked
/// [`secret`](crate::schema::FieldSchema::secret) by `#[derive(Config)]`.
impl<T: DescribedValue> DescribedValue for Secret<T> {
    fn describe() -> ValueSchema {
        T::describe()
    }
}

#[cfg(test)]
mod tests;
