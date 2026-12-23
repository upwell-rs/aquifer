//! The per-format editor: a format that opens its own text as a document to edit.

use crate::format::Format;
use crate::write::WriteError;
use crate::{ConfigValue, TemplateError};

/// A format that writes an edit back into a document of its own.
///
/// Opt-in, like [`Render`](crate::format::Render): a format that does not implement it cannot
/// be edited, and a set containing it is not an [`EditSet`](crate::format::EditSet), so the edit
/// API does not exist for that set. Every built-in format implements it.
///
/// A format that renders opts in with [`Rewrite`](crate::format::Rewrite), which rewrites the
/// whole document from the file's own tree with the edits applied:
///
/// ```
/// use aquifer::format::{Decode, Edit, Format, FormatError, FormatId, Render, RenderError, Rewrite};
/// use aquifer::{ConfigValue, TemplateError};
/// use serde::de::DeserializeOwned;
///
/// struct Lines;
///
/// impl Format for Lines {
///     const ID: FormatId = FormatId::new("lines");
///     const EXTENSIONS: &'static [&'static str] = &["lines"];
/// }
///
/// impl<T: DeserializeOwned> Decode<T> for Lines {
///     fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
///         Err(FormatError::unsupported(Self::ID))
///     }
/// }
///
/// impl Render for Lines {
///     fn render(_value: &ConfigValue) -> Result<String, RenderError> {
///         Ok(String::new())
///     }
/// }
///
/// impl Edit for Lines {
///     type Document = Rewrite<Self>;
///
///     fn open(text: &str) -> Result<Self::Document, TemplateError> {
///         Rewrite::open(text)
///     }
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot write settings back",
    note = "implement `aquifer::format::Edit` for it; `type Document = Rewrite<Self>` rewrites whole documents with its `Render` impl"
)]
pub trait Edit: Format {
    /// A document of this format, open for editing.
    type Document: Document;

    /// Opens `text` for editing. An empty text is a new, empty document.
    fn open(text: &str) -> Result<Self::Document, TemplateError>;
}

/// A document open for editing. Paths are key segments from the root; every segment but the
/// last names a table, or a table to create.
pub trait Document {
    /// Sets the node at `path` to `value`, creating missing tables. String leaves are written
    /// as [`ConfigStr::to_source`](crate::ConfigStr::to_source), as `Render` writes them.
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError>;

    /// Removes the node at `path`. `false` when it was absent.
    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError>;

    /// The edited text.
    fn finish(self) -> Result<String, WriteError>;
}
