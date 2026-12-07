//! Config text formats and the static sets they compose into.
//!
//! A [`Format`] is a stateless type that parses source text into the shared
//! [`ConfigValue`] tree, parsing `${…}` placeholders in every string leaf so everything
//! downstream is format-agnostic. Several compose into a [`FormatSet`], a type-level list such
//! as `Cons<MyFormat, Enabled>`, and a lookup by extension recurses through that list's types:
//! the format is a static choice, with no runtime list of formats.
//!
//! # Writing a tree back
//!
//! A format that can also write implements [`Render`], a separate trait, so a format that only
//! reads has no method that only fails. Every built-in format renders. A set whose formats all
//! render is a [`RenderSet`], and [`RenderSet::render_by_extension`] picks the format the same
//! way parsing does: the first one that claims the extension.
//!
//! Rendering writes the raw tree. A placeholder stays its `${…}` source text, default
//! included, and is never resolved, so parsing the output gives the tree back: for a tree the
//! format can represent, `F::parse(&F::render(&tree)?)? == tree`. A node the format cannot
//! represent, such as `null` in TOML or an integer past its range, is a [`RenderError`] naming
//! the format and the node's path, never a silent change and never the value itself.
//!
//! TOML reads a table's keys in sorted order, so a TOML round trip keeps a table's entries but
//! sorts them.

#[cfg(feature = "write")]
mod edit;
mod id;
#[cfg(feature = "json")]
pub mod json;
#[cfg(feature = "json5")]
pub mod json5;
mod render;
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
#[cfg(feature = "yaml")]
pub use self::yaml::Yaml;
#[cfg(all(
    feature = "write",
    any(feature = "json", feature = "json5", feature = "sonic-rs")
))]
pub use edit::JsonDocument;
#[cfg(feature = "write")]
pub use edit::{Document, Edit, EditSet, Edits, Rewrite};
#[cfg(feature = "write")]
pub(crate) use edit::{EditFn, surgery};
pub use id::FormatId;
pub use render::{RenderError, RenderErrorKind, RenderSet};
pub use set::{Cons, Enabled, FormatSet, Nil};
pub use syntax::{Location, SyntaxError};

use crate::{ConfigValue, TemplateError};

/// A config text format, implemented by a stateless type (usually a unit struct). Every format
/// is also a [`FormatSet`] of one.
pub trait Format: 'static {
    /// The format's identifier.
    const ID: FormatId;

    /// The file extensions this format claims by default, without the dot.
    const EXTENSIONS: &'static [&'static str];

    /// Parses source text into the normalized tree, parsing `${…}` in every string leaf.
    ///
    /// Text the format cannot read is a [`TemplateErrorKind::Syntax`] holding a
    /// [`SyntaxError`]: where the parser stopped, never the text, which may hold credentials.
    ///
    /// [`TemplateErrorKind::Syntax`]: crate::TemplateErrorKind::Syntax
    fn parse(text: &str) -> Result<ConfigValue, TemplateError>;
}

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

#[cfg(test)]
mod tests;
