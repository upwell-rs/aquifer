//! [`Secret<T>`]: a config value that never prints itself.

use std::fmt;

use serde::{Deserialize, Deserializer};

use crate::schema::{DescribedValue, ValueSchema};

#[cfg(feature = "zeroize")]
mod zeroize;

/// A config value whose `Debug` output is redacted.
///
/// `Secret<T>` deserializes exactly like `T`: it binds from a file value, a `${…}` placeholder
/// or a default, with the same coercion (`Secret<u16>` reads `"${PORT}"` as a number). Its
/// `Debug` prints `Secret(..)` and never the value, so a `#[derive(Debug)]` config type, a log
/// line or a panic message cannot show it. Reading the value takes an explicit call to
/// [`expose`](Self::expose) or [`into_exposed`](Self::into_exposed), which is easy to grep
/// for in review.
///
/// ```
/// use aquifer::{ConfigValue, MapResolver, ResolverChain, Secret, decode};
///
/// #[derive(Debug, serde::Deserialize)]
/// struct Database {
///     password: Secret<String>,
/// }
///
/// aquifer::codec_via_serde!(Database);
///
/// let tree = ConfigValue::Table(vec![(
///     "password".to_string(),
///     ConfigValue::parsed_str("${DB_PASSWORD}")?,
/// )]);
/// let values = [("DB_PASSWORD".to_string(), "hunter2".to_string())].into();
/// let resolvers = ResolverChain(vec![Box::new(MapResolver(values))]);
///
/// let database: Database = decode(&tree, &resolvers)?;
///
/// assert_eq!(database.password.expose(), "hunter2");
/// assert_eq!(format!("{database:?}"), "Database { password: Secret(..) }");
/// # Ok::<(), aquifer::TemplateError>(())
/// ```
///
/// # What it deliberately lacks
///
/// `Secret<T>` implements neither `Display`, `Serialize`, `PartialEq` nor `Hash`, so a secret
/// cannot be printed, dumped back into a config file or a JSON response, or compared, by
/// accident. Without `Display`, `secret.to_string()` does not compile, rather than silently
/// producing a redacted string where the value was meant. Compare or serialize the exposed
/// value when that is really what you want.
///
/// # What it does not protect
///
/// `Secret<T>` keeps a value out of formatted output; it does not encrypt or lock memory. The
/// value is a plain `T` inside, and aquifer's raw config tree (the merged `ConfigValue`) and
/// the strings your resolvers return still hold the source text a secret was read from. A
/// reload remembers only a keyed hash of each resolved placeholder value, never the value
/// itself. With the `zeroize` feature, `Secret<T>` implements `Zeroize`, and
/// `Secret<Zeroizing<T>>` wipes the value when it is dropped (see the crate docs).
#[derive(Clone, Default)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    /// Wraps `value`.
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// The secret value. Every read of a secret goes through this method or
    /// [`into_exposed`](Self::into_exposed), so a search for `expose` finds them all.
    pub const fn expose(&self) -> &T {
        &self.0
    }

    /// Consumes the wrapper and returns the secret value.
    pub fn into_exposed(self) -> T {
        self.0
    }
}

impl<T> From<T> for Secret<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(..)")
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Secret<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self)
    }
}

/// A secret has the shape of its value; the field holding it is marked
/// [`secret`](crate::schema::FieldSchema::secret) by `#[derive(Config)]`.
impl<T: DescribedValue> DescribedValue for Secret<T> {
    fn describe() -> ValueSchema {
        T::describe()
    }
}

#[cfg(test)]
mod tests;
