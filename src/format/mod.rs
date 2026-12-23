//! Config text formats and the static sets they compose into.
//!
//! The formats and sets are `upwell-format`'s, re-exported here. A [`Format`] is a stateless
//! type that decodes text through serde, and several compose into a [`FormatSet`], a type-level
//! list such as `Cons<MyFormat, Enabled>`: the format is a static choice, with no runtime list
//! of formats. [`parse`], [`parse_by_extension`] and the other functions here read a document
//! into the shared [`ConfigValue`] tree, parsing `${…}` placeholders in every string leaf so
//! everything downstream is format-agnostic. A table holds each key once, in every format: a
//! repeated key is an error, and so is a null one.
//!
//! With the `json5` feature, `.json` files are read by `Json5`, which reads everything JSON does
//! and also comments, trailing commas and unquoted keys. They are still written as strict JSON
//! whenever `json` or `sonic-rs` is on.
//!
//! # A format of your own
//!
//! Implement [`Format`] and [`Decode<T>`](Decode) for every `T: DeserializeOwned`, and the type
//! is a config format: it is a set of one ([`ConfigFormats`]), and composes with the others.
//! There is no aquifer trait to implement.
//!
//! ```
//! use aquifer::format::{Decode, Format, FormatError, FormatId};
//! use aquifer::ConfigManager;
//! use aquifer::sources::Memory;
//! use serde::de::DeserializeOwned;
//! use serde::de::value::{Error, MapDeserializer};
//!
//! /// `key=value` lines.
//! struct Lines;
//!
//! impl Format for Lines {
//!     const ID: FormatId = FormatId::new("lines");
//!     const EXTENSIONS: &'static [&'static str] = &["env"];
//! }
//!
//! impl<T: DeserializeOwned> Decode<T> for Lines {
//!     fn decode(bytes: &[u8]) -> Result<T, FormatError> {
//!         let text = std::str::from_utf8(bytes).map_err(|_| FormatError::syntax(Self::ID))?;
//!         let entries = text.lines().filter_map(|line| line.split_once('='));
//!
//!         T::deserialize(MapDeserializer::<_, Error>::new(entries))
//!             .map_err(|_| FormatError::data(Self::ID))
//!     }
//! }
//!
//! let manager = ConfigManager::builder()
//!     .source(Memory::new(Lines, "port=8080"))
//!     .load()?;
//!
//! assert_eq!(manager.get::<String>("port")?, "8080");
//! # Ok::<(), aquifer::ConfigError>(())
//! ```
//!
//! Aquifer drops the source of every [`FormatError`], since a parser's message quotes the
//! document. Give an error a location and a fixed reason instead.
//!
//! # Writing a tree back
//!
//! A format that can also write implements [`Render`], a separate trait, so a format that only
//! reads has no method that only fails. Every built-in format renders. A set whose formats all
//! render is a [`RenderSet`], and [`RenderSet::render_by_extension`] picks the format that
//! writes it: the first claimant that is not [lenient](Format::LENIENT), or else the first one.
//!
//! Rendering writes the raw tree. A placeholder stays its `${…}` source text, default
//! included, and is never resolved, so parsing the output gives the tree back: for a tree the
//! format can represent, `parse::<F>(&F::render(&tree)?)? == tree`. A node the format cannot
//! represent, such as `null` in TOML or an integer past its range, is a [`RenderError`] naming
//! the format and the node's path, never a silent change and never the value itself.
//!
//! TOML reads a table's keys in sorted order, so a TOML round trip keeps a table's entries but
//! sorts them.
#![cfg_attr(feature = "write", doc = include_str!("editing.md"))]

#[cfg(feature = "json")]
pub mod json;
#[cfg(feature = "json5")]
pub mod json5;
mod render;
#[cfg(feature = "ron")]
pub mod ron;
#[cfg(feature = "sonic-rs")]
pub mod sonic;
#[cfg(feature = "toml")]
pub mod toml;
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
#[cfg(feature = "yaml")]
pub use self::yaml::Yaml;
pub use aquifer_value::format::{
    ConfigFormats, Cons, Decode, DecodeSet, Enabled, Format, FormatError, FormatErrorKind,
    FormatId, FormatSet, IntRange, Key, Location, Nil, claims, extensions, first_id, parse,
    parse_by_extension, parse_by_id, parse_first, writer_by_extension,
};
pub use aquifer_value::{ParseError, ParseErrorKind};
#[cfg(feature = "write")]
pub(crate) use render::REPEATED_KEY;
#[cfg(feature = "write")]
pub(crate) use render::limits::check_at;
#[cfg(feature = "write")]
pub(crate) use render::node::Node;
pub use render::{RenderError, RenderErrorKind, RenderSet};
#[cfg(all(
    feature = "write",
    any(feature = "json", feature = "json5", feature = "sonic-rs")
))]
pub use upwell_format::edit::JsonDocument;
#[cfg(feature = "write")]
pub use upwell_format::edit::{Document, Edit, EditSet, Edits, Rewrite, Value, to_value};
#[cfg(feature = "write")]
pub use upwell_format::{Encode, Limits};

use crate::ConfigValue;

/// A [`Format`] that also writes a tree back to text. Every rendering format is also a
/// [`RenderSet`] of one.
pub trait Render: Format {
    /// Renders `value` as a document of this format.
    ///
    /// Each string leaf is written as its source text ([`ConfigStr::to_source`]), so its
    /// placeholders stay `${…}` and are never resolved. Parsing the output gives `value` back
    /// for any tree the format can represent; a node it cannot represent is a [`RenderError`],
    /// never a silent change.
    ///
    /// [`ConfigStr::to_source`]: crate::ConfigStr::to_source
    fn render(value: &ConfigValue) -> Result<String, RenderError>;
}

/// Every built-in format edits, so [`Enabled`] is an [`EditSet`] under every combination of
/// format features: a built-in format without an editor fails the build.
#[cfg(feature = "write")]
const _: () = {
    const fn edits<S: EditSet>() {}

    edits::<Enabled>()
};

#[cfg(test)]
mod tests;
