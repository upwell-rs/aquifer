//! The edit closure's view of one config file: a recorder that checks each edit against the
//! file's own tree as it is made.

use aquifer_value::{StrKind, to_value};
use serde::Serialize;

use super::editor::EditFn;
use super::{SecretPaths, WriteError, WriteErrorKind, tree};
use crate::ConfigValue;
use crate::format::{Edits, FormatError, Node};
use crate::managed::is_property_path;
use crate::sources::WriteTarget;

/// The reason for a value with a table that no document can hold.
const REPEATED_KEY: &str = "the table repeats this key";

/// The edits to one config file, checked as they are recorded against the file's own tree.
///
/// Each operation is checked when it is made, so `?` stops an edit at the first bad one:
///
/// 1. the path is dotted segments of `[A-Za-z0-9_-]`, as
///    [`ConfigOverlay::set`](crate::ConfigOverlay::set) takes them
///    ([`InvalidPath`](WriteErrorKind::InvalidPath));
/// 2. every ancestor of the path in the file is a table or absent
///    ([`NotATable`](WriteErrorKind::NotATable));
/// 3. a `set` writes no field a bound type declares as a [`Secret`](crate::Secret)
///    ([`Secret`](WriteErrorKind::Secret)). Only fields `#[derive(Config)]` marked are known;
/// 4. a `set` replaces no `${…}` template in the file, unless the edit called
///    [`replace_templates`](FileEdit::replace_templates)
///    ([`Templated`](WriteErrorKind::Templated));
/// 5. the file's format can write the value, and its editor can write it at the path
///    ([`Edit`](WriteErrorKind::Edit)).
///
/// Nothing is written while recording: the file is edited once the edit returns.
pub struct FileEdit<'a> {
    target: &'a WriteTarget,
    text: &'a str,
    tree: ConfigValue,
    edits: Edits,
    secrets: &'a SecretPaths,
    edit: EditFn,
    replace_templates: bool,
}

impl<'a> FileEdit<'a> {
    /// An edit of `target`, whose `text` parses to `tree`, refusing the `secrets` and checking
    /// each value by replaying the edits with `edit`, [`apply`](super::apply) with the
    /// reloader's set.
    pub(crate) fn new(
        target: &'a WriteTarget,
        text: &'a str,
        tree: ConfigValue,
        secrets: &'a SecretPaths,
        edit: EditFn,
    ) -> Self {
        Self {
            target,
            text,
            tree,
            edits: Edits::new(),
            secrets,
            edit,
            replace_templates: false,
        }
    }

    /// The recorded edits, and the tree the edited file must read back as.
    pub(crate) fn into_parts(self) -> (Edits, ConfigValue) {
        (self.edits, self.tree)
    }
}

impl FileEdit<'_> {
    /// The file this edit writes.
    pub fn target(&self) -> &WriteTarget {
        self.target
    }

    /// The node at `path` in this file alone, as written: placeholders unresolved, nothing
    /// from other layers, and this edit's earlier operations applied.
    pub fn get(&self, path: &str) -> Option<&ConfigValue> {
        self.tree.get_path(path)
    }

    /// Sets `path` to `value`, serialized into the tree. A string is a literal: a `$` in it is
    /// written escaped, so it never becomes a placeholder. `None` and `()` are null, which a
    /// format without null, such as TOML, refuses: [`remove`](Self::remove) the key instead.
    pub fn set<T: Serialize + ?Sized>(&mut self, path: &str, value: &T) -> Result<(), WriteError> {
        let segments = segments(path)?;
        let value = to_value(value).map_err(|_| WriteErrorKind::Serialize {
            path: path.to_string(),
        })?;

        self.record_set(path, &segments, value)
    }

    /// Sets `path` to a raw tree, placeholders included, such as
    /// `ConfigValue::parsed_str("${HOME}/themes")?`.
    pub fn set_value(&mut self, path: &str, value: ConfigValue) -> Result<(), WriteError> {
        let segments = segments(path)?;

        self.record_set(path, &segments, value)
    }

    /// Removes `path` from this file. `false` when the file does not hold it. Removing a secret
    /// or a template is allowed, since it writes neither. A removal the file's editor refuses is
    /// [`Edit`](WriteErrorKind::Edit), and is not recorded.
    pub fn remove(&mut self, path: &str) -> Result<bool, WriteError> {
        let segments = segments(path)?;

        if tree::get(&self.tree, &segments).is_none() {
            return Ok(false);
        }

        self.edits.remove(&segments);
        self.replay_last()?;

        Ok(tree::remove(&mut self.tree, &segments))
    }

    /// Lets later `set`s replace a `${…}` template in the file instead of failing with
    /// [`WriteErrorKind::Templated`]. The template is then gone from the file, so whatever it
    /// read, such as an environment variable, no longer applies.
    pub fn replace_templates(&mut self) -> &mut Self {
        self.replace_templates = true;

        self
    }

    /// Records the checked `value` as a [`Node`], which writes each string as its source text, so
    /// a placeholder stays `${…}` and a literal `$` stays escaped.
    fn record_set(
        &mut self,
        path: &str,
        segments: &[&str],
        value: ConfigValue,
    ) -> Result<(), WriteError> {
        self.check(path, segments, &value)?;
        self.edits
            .set(segments, &Node(&value))
            .map_err(|_| WriteErrorKind::Serialize {
                path: path.to_string(),
            })?;

        self.replay_last()?;

        tree::set(&mut self.tree, segments, value)
            .map_err(|depth| not_a_table(path, segments, depth).into())
    }

    /// The checks of a `set`: tables, secrets and templates against the file's tree, and that no
    /// table of `value` repeats a key, since recording the value would keep only the last one.
    fn check(
        &self,
        path: &str,
        segments: &[&str],
        value: &ConfigValue,
    ) -> Result<(), WriteErrorKind> {
        if let Some(depth) = tree::non_table_ancestor(&self.tree, segments) {
            return Err(not_a_table(path, segments, depth));
        }

        if self.secrets.guards(segments, value) {
            return Err(WriteErrorKind::Secret {
                path: path.to_string(),
            });
        }

        if !self.replace_templates
            && let Some(current) = tree::get(&self.tree, segments)
            && let Some(below) = replaced_template(current, Some(value))
        {
            return Err(WriteErrorKind::Templated {
                path: [segments, &below].concat().join("."),
            });
        }

        if let Some(repeated) = tree::repeated_key(path, value) {
            return Err(WriteErrorKind::Edit(
                FormatError::data(self.target.format)
                    .with_path(repeated)
                    .with_reason(REPEATED_KEY),
            ));
        }

        Ok(())
    }

    /// Replays every recorded edit with the file's format, so an operation the format cannot
    /// write is refused now, with the format's own [`FormatError`](crate::FormatError). The last
    /// edit, the only one not yet checked, is then taken back.
    fn replay_last(&mut self) -> Result<(), WriteError> {
        let replayed = (self.edit)(self.target, self.text, &self.edits);

        if let Err(error) = replayed {
            self.edits.undo();

            return Err(error);
        }

        Ok(())
    }
}

/// The segments of the dotted property `path`.
fn segments(path: &str) -> Result<Vec<&str>, WriteError> {
    if !is_property_path(path) {
        return Err(WriteErrorKind::InvalidPath {
            path: path.to_string(),
        }
        .into());
    }

    Ok(path.split('.').collect())
}

/// `path` crosses a non-table, the ancestor named by its first `depth` segments.
fn not_a_table(path: &str, segments: &[&str], depth: usize) -> WriteErrorKind {
    WriteErrorKind::NotATable {
        path: path.to_string(),
        at: segments[..depth].join("."),
    }
}

/// The keys below `current` to the first `${…}` template in it that `replacement` does not
/// keep, or `None` when it keeps them all. An array holding one is named as a whole.
fn replaced_template<'a>(
    current: &'a ConfigValue,
    replacement: Option<&ConfigValue>,
) -> Option<Vec<&'a str>> {
    match current {
        ConfigValue::Str(text) if text.kind() != StrKind::Literal => {
            (replacement != Some(current)).then(Vec::new)
        }
        ConfigValue::Table(entries) => entries.iter().find_map(|(key, item)| {
            let kept = match replacement {
                Some(ConfigValue::Table(kept)) => kept
                    .iter()
                    .find(|(other, _)| other == key)
                    .map(|(_, kept)| kept),
                _ => None,
            };
            let mut below = replaced_template(item, kept)?;

            below.insert(0, key.as_str());

            Some(below)
        }),
        ConfigValue::Array(items) => {
            let kept = |index: usize| match replacement {
                Some(ConfigValue::Array(kept)) => kept.get(index),
                _ => None,
            };
            let replaced = items
                .iter()
                .enumerate()
                .any(|(index, item)| replaced_template(item, kept(index)).is_some());

            replaced.then(Vec::new)
        }
        _ => None,
    }
}

// The fixtures derive `Config`, whose `Codec` and serde attributes need `serde`.
#[cfg(all(test, feature = "serde"))]
mod tests;
