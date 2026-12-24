//! The TOML editor: a `toml_edit` document, so an edit keeps the file's comments, key order,
//! layout and table styles (standard, inline and dotted).

mod container;
mod item;

use toml_edit::DocumentMut;

use self::container::Container;
use super::{LIMITS, Toml};
use crate::ConfigValue;
use crate::error::{TemplateError, TemplateErrorKind};
use crate::format::{
    Document, Format, FormatError, Location, RenderError, RenderErrorKind, surgery,
};
use crate::write::{WriteError, WriteErrorKind};

/// A TOML document open for editing, as [`Toml`]'s [`Edit`](crate::format::Edit) opens it.
///
/// Everything an edit does not touch is written back as it was read: comments, blank lines,
/// key order, quoting and the style of every table. A set of an existing key replaces only its
/// value and keeps the comments around it. A new key goes at the end of its table, spaced like
/// its siblings, and a new table takes the style of the table it is added to: a `[header]`
/// table in a standard table, dotted keys in a dotted one, an inline table in an inline one.
/// A removed key takes its own comments with it, but not the comments above a blank line before
/// it.
pub struct TomlDocument {
    document: DocumentMut,
}

impl TomlDocument {
    /// Parses `text` with `toml_edit`. An empty text is a new, empty document.
    pub(super) fn open(text: &str) -> Result<Self, TemplateError> {
        let document = text.parse::<DocumentMut>().map_err(|error| {
            let mut syntax = FormatError::syntax(Toml::ID);

            if let Some(span) = error.span() {
                syntax = syntax.with_location(Location::of_offset(text.as_bytes(), span.start));
            }

            TemplateErrorKind::Syntax(syntax)
        })?;

        Ok(Self { document })
    }
}

impl Document for TomlDocument {
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError> {
        LIMITS
            .check_at(Toml::ID, path, value)
            .map_err(WriteErrorKind::Render)?;

        let Some((last, parents)) = path.split_last() else {
            return Err(surgery::root_replaced());
        };
        let rendered = |kind| render_error(path, kind);
        let mut container = Container::Table(self.document.as_table_mut());

        for (depth, segment) in parents.iter().enumerate() {
            if !container.contains(segment) {
                let nested = surgery::nest(&path[depth + 1..], value);

                return container.set(segment, &nested).map_err(rendered);
            }

            container = container
                .into_child(segment)
                .ok_or_else(|| surgery::not_a_table(path, depth + 1))?;
        }

        container.set(last, value).map_err(rendered)
    }

    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError> {
        let Some((last, parents)) = path.split_last() else {
            return Err(surgery::root_replaced());
        };
        let mut container = Container::Table(self.document.as_table_mut());

        for segment in parents {
            let Some(child) = container.into_child(segment) else {
                return Ok(false);
            };

            container = child;
        }

        Ok(container.remove(last))
    }

    fn finish(self) -> Result<String, WriteError> {
        Ok(self.document.to_string())
    }
}

/// A node the editor cannot write. The limits are checked first, so this is a gap in them.
fn render_error(path: &[&str], kind: RenderErrorKind) -> WriteError {
    WriteErrorKind::Render(RenderError::new(Toml::ID, path.join("."), kind)).into()
}
