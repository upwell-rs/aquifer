//! The tables of a TOML document an edit walks through and changes: standard and dotted tables,
//! and inline tables.

use toml_edit::{InlineTable, Item, RawString, Table, Value};

use super::item::{self, Style};
use crate::ConfigValue;
use crate::format::RenderErrorKind;

/// A table of the document, open for an edit.
pub(super) enum Container<'a> {
    /// The root, a `[header]` table or a dotted table.
    Table(&'a mut Table),
    /// An inline table (`{ a = 1 }`).
    Inline(&'a mut InlineTable),
}

impl<'a> Container<'a> {
    /// Whether the table holds `key`.
    pub(super) fn contains(&self, key: &str) -> bool {
        match self {
            Self::Table(table) => table.contains_key(key),
            Self::Inline(table) => table.contains_key(key),
        }
    }

    /// The table at `key`, or `None` when the node there is absent or not a table. An array of
    /// tables is not a table.
    pub(super) fn into_child(self, key: &str) -> Option<Container<'a>> {
        match self {
            Self::Table(table) => match table.get_mut(key)? {
                Item::Table(child) => Some(Self::Table(child)),
                Item::Value(Value::InlineTable(child)) => Some(Self::Inline(child)),
                _ => None,
            },
            Self::Inline(table) => match table.get_mut(key)? {
                Value::InlineTable(child) => Some(Self::Inline(child)),
                _ => None,
            },
        }
    }

    /// Sets `key` to `value`: in place when the table holds it, else as a new last entry
    /// spaced like the entries before it.
    pub(super) fn set(self, key: &str, value: &ConfigValue) -> Result<(), RenderErrorKind> {
        match self {
            Self::Table(table) => set_in_table(table, key, value),
            Self::Inline(table) => set_in_inline(table, key, value),
        }
    }

    /// Removes `key`. `false` when the table does not hold it.
    pub(super) fn remove(self, key: &str) -> bool {
        match self {
            Self::Table(table) => remove_from_table(table, key),
            Self::Inline(table) => remove_from_inline(table, key),
        }
    }
}

fn set_in_table(table: &mut Table, key: &str, value: &ConfigValue) -> Result<(), RenderErrorKind> {
    let style = if table.is_dotted() {
        Style::Dotted
    } else {
        Style::Header
    };

    if let Some(old) = table.get_mut(key) {
        *old = item::replacement(old, value, style)?;

        return Ok(());
    }

    let spacing = Spacing::of_last_value(table);

    table.insert(key, item::new_item(value, style)?);

    if let Some(spacing) = spacing {
        spacing.apply(table, key);
    }

    Ok(())
}

fn set_in_inline(
    table: &mut InlineTable,
    key: &str,
    value: &ConfigValue,
) -> Result<(), RenderErrorKind> {
    let mut new = item::inline(value)?;

    if let Some(old) = table.get_mut(key) {
        *new.decor_mut() = old.decor().clone();
        *old = new;

        return Ok(());
    }

    let closing = take_closing_space(table);

    table.insert(key, new);

    if let (Some(closing), Some(added)) = (closing, table.get_mut(key)) {
        added.decor_mut().set_suffix(closing);
    }

    Ok(())
}

/// Removes `key` from a standard or dotted table. Comments above a blank line before it belong
/// to what precedes it, so they move to the next key. A table left empty is shown, so it still
/// reads as an empty table.
fn remove_from_table(table: &mut Table, key: &str) -> bool {
    let detached = table
        .key(key)
        .and_then(|removed| removed.leaf_decor().prefix())
        .and_then(RawString::as_str)
        .map(detached_comments)
        .unwrap_or_default();
    let next = next_value_key(table, key);

    if table.remove(key).is_none() {
        return false;
    }

    if let Some(mut next) = next.as_deref().and_then(|next| table.key_mut(next))
        && !detached.is_empty()
    {
        let decor = next.leaf_decor_mut();
        let prefix = decor.prefix().and_then(RawString::as_str).unwrap_or("");

        decor.set_prefix(format!("{detached}{prefix}"));
    }

    if table.is_empty() {
        table.set_implicit(false);
        table.set_dotted(false);
    }

    true
}

/// Removes `key` from an inline table, handing the space before the closing brace to the new
/// last entry when the removed one was last.
fn remove_from_inline(table: &mut InlineTable, key: &str) -> bool {
    let was_last = table.iter().last().is_some_and(|(last, _)| last == key);
    let Some(removed) = table.remove(key) else {
        return false;
    };

    if was_last
        && let Some(closing) = removed.decor().suffix().cloned()
        && let Some((_, last)) = table.iter_mut().last()
    {
        last.decor_mut().set_suffix(closing);
    }

    true
}

/// The key of the first key-value entry after `key` in `table`, which the comments above `key`
/// may move to.
fn next_value_key(table: &Table, key: &str) -> Option<String> {
    table
        .iter()
        .skip_while(|(other, _)| *other != key)
        .skip(1)
        .find(|(_, item)| item.is_value())
        .map(|(next, _)| next.to_string())
}

/// The part of a key's `prefix` up to its last blank line: what is separated from the key, and
/// so is not about it.
fn detached_comments(prefix: &str) -> String {
    let mut end = 0;
    let mut offset = 0;

    for line in prefix.split_inclusive('\n') {
        offset += line.len();

        if line.ends_with('\n') && line.trim().is_empty() {
            end = offset;
        }
    }

    prefix[..end].to_string()
}

/// Takes the space before an inline table's closing brace off its last entry, for the entry
/// added after it.
fn take_closing_space(table: &mut InlineTable) -> Option<RawString> {
    let (_, last) = table.iter_mut().last()?;
    let closing = last.decor().suffix().cloned();

    last.decor_mut().set_suffix("");

    closing
}

/// The whitespace around a key-value entry: its indentation, the space before `=` and the
/// space after it.
struct Spacing {
    indent: String,
    before_equals: String,
    after_equals: String,
}

impl Spacing {
    /// The spacing of the last key-value entry of `table`, or `None` when it has none.
    fn of_last_value(table: &Table) -> Option<Self> {
        let (key, value) = table
            .iter()
            .filter_map(|(key, item)| Some((key, item.as_value()?)))
            .last()?;
        let leaf = table.key(key)?.leaf_decor();
        let indent = leaf
            .prefix()
            .and_then(RawString::as_str)
            .map(|prefix| prefix.rsplit('\n').next().unwrap_or(prefix))
            .filter(|indent| indent.trim().is_empty())
            .unwrap_or("");

        Some(Self {
            indent: indent.to_string(),
            before_equals: whitespace(leaf.suffix()).unwrap_or(" ").to_string(),
            after_equals: whitespace(value.decor().prefix())
                .unwrap_or(" ")
                .to_string(),
        })
    }

    /// Spaces the entry at `key` of `table` this way.
    fn apply(self, table: &mut Table, key: &str) {
        if let Some(value) = table.get_mut(key).and_then(Item::as_value_mut) {
            value.decor_mut().set_prefix(self.after_equals);
        } else {
            return;
        }

        if let Some(mut added) = table.key_mut(key) {
            let decor = added.leaf_decor_mut();

            decor.set_prefix(self.indent);
            decor.set_suffix(self.before_equals);
        }
    }
}

/// `raw` when it is only whitespace.
fn whitespace(raw: Option<&RawString>) -> Option<&str> {
    raw.and_then(RawString::as_str)
        .filter(|text| text.trim().is_empty())
}
