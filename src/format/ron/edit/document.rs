//! The RON document open for editing, and what it shares between setting and removing: walking
//! a path through the document's tables and naming what stops the walk.

use super::lex::{LexError, lex};
use super::locate::{Malformed, Node, Structure, Table, Value};
use super::splice::{Layout, Splices};
use super::{remove, set};
use crate::error::TemplateErrorKind;
use crate::format::{Document, Format, Ron, SyntaxError};
use crate::write::{WriteError, WriteErrorKind};
use crate::{ConfigValue, TemplateError};

/// A RON document open for editing, which keeps its comments, order and layout.
///
/// Setting a value replaces only that value's text, and a new key goes after the last entry of
/// its table, indented and separated like its siblings: as `field: value` in a struct and as
/// `"key": value` in a map. Removing a key deletes its entry and separator. New values are
/// written as [`Ron`]'s [`Render`](crate::format::Render) writes them, so a new table is a map.
///
/// A path through a number range, which RON reads as a table of `start` and `end`, is
/// [`WriteErrorKind::Shape`]: the editor does not rewrite one in place.
///
/// It has no `Debug`: its text holds the file's values.
pub struct RonDocument {
    text: String,
}

impl RonDocument {
    /// Opens `text`. A text with no value (empty, or only comments and `#![…]` attributes) is a
    /// new, empty document, which keeps that text above the value it gains.
    pub(in crate::format) fn open(text: &str) -> Result<Self, TemplateError> {
        let tokens = match lex(text) {
            Ok(tokens) => tokens,
            Err(LexError { offset, reason }) => {
                Ron::parse(text)?;

                return Err(syntax(text, offset, reason));
            }
        };
        let root = Structure::new(text, &tokens).root();

        if !matches!(root, Ok(None)) {
            Ron::parse(text)?;
        }

        if root.is_err() {
            return Err(syntax(text, 0, "unsupported document attribute"));
        }

        Ok(Self {
            text: text.to_string(),
        })
    }

    /// Plans an edit at `path` against the current text with `plan`, then applies it. `plan`
    /// returns `None` when there is nothing to change.
    fn edit(
        &mut self,
        path: &[&str],
        plan: impl FnOnce(Walk<'_>) -> Result<Option<Splices>, WriteError>,
    ) -> Result<bool, WriteError> {
        let tokens = lex(&self.text).map_err(|_| unreadable(path))?;
        let walk = Walk {
            structure: Structure::new(&self.text, &tokens),
            layout: Layout { text: &self.text },
            path,
        };
        let Some(splices) = plan(walk)? else {
            return Ok(false);
        };

        splices.apply(&mut self.text);

        Ok(true)
    }
}

impl Document for RonDocument {
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError> {
        self.edit(path, |walk| set::plan(&walk, value).map(Some))
            .map(drop)
    }

    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError> {
        self.edit(path, |walk| remove::plan(&walk))
    }

    fn finish(self) -> Result<String, WriteError> {
        Ok(self.text)
    }
}

/// An edit at `path` being planned against the document's current text.
pub(super) struct Walk<'a> {
    pub(super) structure: Structure<'a>,
    pub(super) layout: Layout<'a>,
    pub(super) path: &'a [&'a str],
}

impl Walk<'_> {
    /// The document's value, or `None` when it has none yet.
    pub(super) fn root(&self) -> Result<Option<Value>, WriteError> {
        self.structure
            .root()
            .map_err(|Malformed| unreadable(self.path))
    }

    /// What `value` is.
    pub(super) fn node(&self, value: Value) -> Result<Node, WriteError> {
        self.structure
            .node(value)
            .map_err(|Malformed| unreadable(self.path))
    }

    /// The table `value` is, or `None` when it is not a table. A number range is
    /// [`WriteErrorKind::Shape`].
    pub(super) fn table(&self, value: Value) -> Result<Option<Table>, WriteError> {
        match self.node(value)? {
            Node::Table(table) => Ok(Some(table)),
            Node::Range => Err(shape(self.path, "a number range is not edited in place")),
            Node::Other => Ok(None),
        }
    }

    /// [`WriteErrorKind::Shape`] for the path, with a fixed `reason`.
    pub(super) fn shape(&self, reason: &'static str) -> WriteError {
        shape(self.path, reason)
    }

    /// [`WriteErrorKind::NotATable`] for the first `depth` segments of the path.
    pub(super) fn not_a_table(&self, depth: usize) -> WriteError {
        WriteErrorKind::NotATable {
            path: self.path.join("."),
            at: self.path[..depth].join("."),
        }
        .into()
    }
}

fn shape(path: &[&str], reason: &'static str) -> WriteError {
    WriteErrorKind::Shape {
        path: path.join("."),
        reason,
    }
    .into()
}

/// The text no longer reads as the RON the editor understands: a gap in the editor, since
/// [`RonDocument::open`] checked it with `Ron::parse`.
fn unreadable(path: &[&str]) -> WriteError {
    shape(path, "the RON editor cannot read the document's structure")
}

/// A syntax error of RON at byte `offset` of `text`, with a fixed `reason`.
fn syntax(text: &str, offset: usize, reason: &'static str) -> TemplateError {
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rfind('\n')
        .map_or(before, |newline| &before[newline + 1..])
        .chars()
        .count()
        + 1;

    TemplateErrorKind::Syntax(SyntaxError::at(Ron::ID, line, column).with_reason(reason)).into()
}
