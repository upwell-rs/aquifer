//! Config text formats, the static sets they compose into, and the built-in formats' parsers.
//!
//! A [`Format`] is a stateless type that parses source text into the shared [`ConfigValue`]
//! tree, parsing `${…}` placeholders in every string leaf so everything downstream is
//! format-agnostic. Several compose into a [`FormatSet`], a type-level list such as
//! `Cons<MyFormat, Enabled>`, and a lookup by extension recurses through that list's types:
//! the format is a static choice, with no runtime list of formats. Each built-in format is
//! behind the feature of the same name.

mod id;
#[cfg(feature = "json")]
pub mod json;
#[cfg(feature = "json5")]
pub mod json5;
#[cfg(feature = "ron")]
pub mod ron;
mod set;
#[cfg(feature = "sonic-rs")]
pub mod sonic;
mod syntax;
#[cfg(feature = "toml")]
pub mod toml;
#[cfg(any(
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod tree;
#[cfg(feature = "yaml")]
pub mod yaml;

#[cfg(feature = "json")]
pub use self::json::Json;
#[cfg(feature = "json5")]
pub use self::json5::Json5;
#[cfg(feature = "ron")]
pub use self::ron::Ron;
#[cfg(feature = "sonic-rs")]
pub use self::sonic::SonicJson;
#[cfg(feature = "toml")]
pub use self::toml::Toml;
#[cfg(any(
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
#[doc(hidden)]
pub use self::tree::Raw;
#[cfg(feature = "yaml")]
pub use self::yaml::Yaml;
pub use id::FormatId;
pub use set::{Cons, Enabled, FormatSet, Nil};
pub use syntax::{Location, SyntaxError};

use crate::{ConfigValue, ParseError};

/// A config text format, implemented by a stateless type (usually a unit struct). Every format
/// is also a [`FormatSet`] of one.
pub trait Format: 'static {
    /// The format's identifier.
    const ID: FormatId;

    /// The file extensions this format claims by default, without the dot.
    const EXTENSIONS: &'static [&'static str];

    /// Parses source text into the normalized tree, parsing `${…}` in every string leaf.
    ///
    /// Text the format cannot read is a [`ParseErrorKind::Syntax`] holding a
    /// [`SyntaxError`]: where the parser stopped, never the text, which may hold credentials.
    ///
    /// [`ParseErrorKind::Syntax`]: crate::ParseErrorKind::Syntax
    fn parse(text: &str) -> Result<ConfigValue, ParseError>;
}

#[cfg(test)]
mod tests;
