//! Config text formats and the static sets they compose into.
//!
//! A [`Format`] is a stateless type that parses source text into the shared
//! [`ConfigValue`](crate::ConfigValue) tree, parsing `${…}` placeholders in every string leaf so
//! everything downstream is format-agnostic. Formats compose into a [`FormatSet`], a type-level
//! list such as `Cons<MyFormat, Enabled>`, which [`Formats`] converts once into the runtime list
//! that searches use.

mod any;
mod formats;
mod id;
mod set;
#[cfg(feature = "toml")]
pub mod toml;
#[cfg(feature = "yaml")]
pub mod yaml;

#[cfg(feature = "toml")]
pub use self::toml::Toml;
#[cfg(feature = "yaml")]
pub use self::yaml::Yaml;
pub use any::{AnyFormat, Format};
pub use formats::Formats;
pub use id::FormatId;
pub use set::{Cons, Enabled, FormatSet, Nil};

#[cfg(test)]
mod tests;
