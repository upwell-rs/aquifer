//! The YAML editor: a `yaml-edit` syntax tree, so an edit keeps the file's comments, key order,
//! layout and the block or flow style of every mapping.

use std::str::FromStr;

use yaml_edit::{Mapping, MappingEntry, SyntaxKind, YamlError, YamlNode};

use super::{LIMITS, Yaml};
use crate::ConfigValue;
use crate::error::{TemplateError, TemplateErrorKind};
use crate::format::{
    Document, Format, FormatError, Location, Render, RenderError, RenderErrorKind, surgery,
};
use crate::write::{WriteError, WriteErrorKind};

/// A YAML document open for editing, as [`Yaml`]'s [`Edit`](crate::format::Edit) opens it.
///
/// Everything an edit does not touch is written back as it was read: comments, blank lines, key
/// order, quoting, and the block or flow style of every mapping. A set of an existing key
/// replaces only its value and keeps its comment. A new key goes at the end of its mapping,
/// indented like its siblings. A removed key takes its own line and comment with it.
///
/// An edit never changes what an alias reads. A path that runs through an alias or a tagged
/// node, or through or onto a node that holds an anchor, is a
/// [`WriteErrorKind::Shape`] instead.
pub struct YamlDocument {
    document: yaml_edit::Document,
}

impl YamlDocument {
    /// Parses `text` with `yaml-edit`. An empty text is a new, empty mapping.
    pub(super) fn open(text: &str) -> Result<Self, TemplateError> {
        if text.trim().is_empty() {
            return Ok(Self {
                document: yaml_edit::Document::new_mapping(),
            });
        }

        let document = yaml_edit::Document::from_str(text)
            .map_err(|error| TemplateErrorKind::Syntax(syntax_error(&error)))?;

        Ok(Self { document })
    }

    /// The mapping holding the last segment of `path`, or the depth at which the path leaves
    /// the document's mappings: a missing key, to create from there, or a node that is not a
    /// mapping.
    fn parent(&self, path: &[&str]) -> Result<Walk, WriteError> {
        let Some(mut mapping) = self.document.as_mapping() else {
            return Ok(Walk::Stopped(0));
        };

        for (depth, segment) in path[..path.len() - 1].iter().enumerate() {
            let Some(entry) = mapping.find_entry_by_key(*segment) else {
                return Ok(Walk::Missing(mapping, depth));
            };

            if has_own_anchor(&entry) {
                return Err(shape(
                    path,
                    "a table on the path holds an anchor an alias may read",
                ));
            }

            mapping = match entry.value_node() {
                Some(YamlNode::Mapping(child)) => child,
                Some(YamlNode::Alias(_)) => {
                    return Err(shape(path, "the path runs through an alias"));
                }
                Some(YamlNode::TaggedNode(_)) => {
                    return Err(shape(path, "the path runs through a tagged node"));
                }
                _ => return Ok(Walk::Stopped(depth + 1)),
            };
        }

        Ok(Walk::Found(mapping))
    }
}

/// Where a walk to the mapping holding a path's last segment ended.
enum Walk {
    /// At that mapping.
    Found(Mapping),
    /// At a mapping that lacks the segment at this index.
    Missing(Mapping, usize),
    /// At the node this many segments down, which is absent or not a mapping.
    Stopped(usize),
}

impl Document for YamlDocument {
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError> {
        LIMITS
            .check_at(Yaml::ID, path, value)
            .map_err(WriteErrorKind::Render)?;

        let Some(last) = path.last() else {
            return Err(surgery::root_replaced());
        };

        match self.parent(path)? {
            Walk::Found(mapping) => {
                if let Some(entry) = mapping.find_entry_by_key(*last)
                    && holds_anchor(&entry)
                {
                    return Err(shape(path, "the value holds an anchor an alias may read"));
                }

                mapping.set(*last, &node(path, value)?);
            }
            Walk::Missing(mapping, depth) => {
                let nested = surgery::nest(&path[depth + 1..], value);

                mapping.set(path[depth], &node(path, &nested)?);
            }
            Walk::Stopped(0) => {
                let nested = surgery::nest(&path[1..], value);

                if !self.document.set(path[0], &node(path, &nested)?) {
                    return Err(surgery::not_a_table(path, 0));
                }
            }
            Walk::Stopped(depth) => return Err(surgery::not_a_table(path, depth)),
        }

        Ok(())
    }

    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError> {
        let Some(last) = path.last() else {
            return Err(surgery::root_replaced());
        };
        let Walk::Found(mapping) = self.parent(path)? else {
            return Ok(false);
        };
        let Some(entry) = mapping.find_entry_by_key(*last) else {
            return Ok(false);
        };

        if holds_anchor(&entry) {
            return Err(shape(path, "the value holds an anchor an alias may read"));
        }

        Ok(mapping.remove(*last).is_some())
    }

    fn finish(self) -> Result<String, WriteError> {
        Ok(self.document.to_string())
    }
}

/// `value` rendered by [`Yaml`]'s `Render` impl and read back as a node to insert, so it is
/// quoted exactly as `Render` quotes it.
fn node(path: &[&str], value: &ConfigValue) -> Result<yaml_edit::Document, WriteError> {
    let render_error = |kind| -> WriteError {
        WriteErrorKind::Render(RenderError::new(Yaml::ID, path.join("."), kind)).into()
    };
    let text = Yaml::render(value).map_err(|error| render_error(error.kind()))?;

    yaml_edit::Document::from_str(&text).map_err(|_| {
        render_error(RenderErrorKind::Unsupported(
            "the YAML editor cannot read the rendered value",
        ))
    })
}

/// Whether `entry`'s key or value holds an anchor, which an alias elsewhere may read.
fn holds_anchor(entry: &MappingEntry) -> bool {
    yaml_edit::lex(&entry.to_string())
        .iter()
        .any(|(kind, _)| *kind == SyntaxKind::ANCHOR)
}

/// Whether the node of `entry` carries an anchor of its own (`key: &name`), rather than only
/// nodes below it: an anchor between its colon and its first content.
fn has_own_anchor(entry: &MappingEntry) -> bool {
    let text = entry.to_string();
    let tokens = yaml_edit::lex(&text);

    tokens
        .iter()
        .skip_while(|(kind, _)| *kind != SyntaxKind::COLON)
        .skip(1)
        .take_while(|(kind, _)| {
            matches!(
                kind,
                SyntaxKind::WHITESPACE
                    | SyntaxKind::NEWLINE
                    | SyntaxKind::INDENT
                    | SyntaxKind::COMMENT
                    | SyntaxKind::ANCHOR
                    | SyntaxKind::TAG
            )
        })
        .any(|(kind, _)| *kind == SyntaxKind::ANCHOR)
}

/// The edit of `path` the editor cannot make in place without changing what an alias reads.
fn shape(path: &[&str], reason: &'static str) -> WriteError {
    WriteErrorKind::Shape {
        path: path.join("."),
        reason,
    }
    .into()
}

/// `error` as a [`FormatError`] keeping its location, and dropping its message, which may
/// quote the text.
fn syntax_error(error: &YamlError) -> FormatError {
    let syntax = FormatError::syntax(Yaml::ID);
    let location = match error {
        YamlError::Parse {
            line: Some(line),
            column: Some(column),
            ..
        } => Location::new(*line, *column),
        _ => None,
    };

    match location {
        Some(location) => syntax.with_location(location),
        None => syntax,
    }
}
