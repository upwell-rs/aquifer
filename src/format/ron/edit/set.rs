//! Setting a value: replacing an existing value's text, or adding an entry after the last one
//! of its table in its siblings' style.

use super::document::Walk;
use super::lex::{is_ident_continue, is_ident_start, is_raw_ident_char};
use super::locate::{Style, Table, Value};
use super::splice::Splices;
use crate::ConfigValue;
use crate::format::{Render, Ron};
use crate::write::{WriteError, WriteErrorKind};

/// The indentation of one level inside a new, empty table: `ron`'s own.
const INDENT: &str = "    ";

/// The splices that set the walk's path to `value`, creating missing tables.
pub(super) fn plan(walk: &Walk<'_>, value: &ConfigValue) -> Result<Splices, WriteError> {
    let Some(root) = walk.root()? else {
        return create(walk, &nest(walk.path, value));
    };
    let Some((last, parents)) = walk.path.split_last() else {
        return replace(walk, root, value);
    };
    let mut table = walk.table(root)?.ok_or_else(|| walk.not_a_table(0))?;

    for (depth, segment) in parents.iter().enumerate() {
        let Some(found) = table.entry(segment) else {
            return add(walk, &table, segment, &nest(&walk.path[depth + 1..], value));
        };
        let child = found.value;

        table = walk
            .table(child)?
            .ok_or_else(|| walk.not_a_table(depth + 1))?;
    }

    match table.entry(last) {
        Some(found) => replace(walk, found.value, value),
        None => add(walk, &table, last, value),
    }
}

/// `value` under the tables `path` names, innermost last.
fn nest(path: &[&str], value: &ConfigValue) -> ConfigValue {
    path.iter().rev().fold(value.clone(), |inner, segment| {
        ConfigValue::Table(vec![((*segment).to_string(), inner)])
    })
}

/// `value` as `Ron::render` writes it, laid out at `indent`.
fn render(walk: &Walk<'_>, value: &ConfigValue, indent: &str) -> Result<String, WriteError> {
    let rendered = Ron::render(value).map_err(WriteErrorKind::Render)?;

    Ok(walk.layout.indented(&rendered, indent))
}

/// The document's first value, after whatever comments and attributes the text already holds.
fn create(walk: &Walk<'_>, value: &ConfigValue) -> Result<Splices, WriteError> {
    let text = walk.layout.text;
    let newline = walk.layout.newline();
    let separator = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        newline
    };
    let mut splices = Splices::default();

    splices.insert(
        text.len(),
        format!("{separator}{}{newline}", render(walk, value, "")?),
    );

    Ok(splices)
}

/// Replaces the text of `old` with `value`.
fn replace(walk: &Walk<'_>, old: Value, value: &ConfigValue) -> Result<Splices, WriteError> {
    let span = walk.structure.span(old);
    let indent = walk.layout.indent(span.start);
    let mut splices = Splices::default();

    splices.replace(span, render(walk, value, indent)?);

    Ok(splices)
}

/// Adds `name: value` after the last entry of `table`, on a line of its own when the entries
/// are on lines of their own, with a trailing comma when the last entry has one.
fn add(
    walk: &Walk<'_>,
    table: &Table,
    name: &str,
    value: &ConfigValue,
) -> Result<Splices, WriteError> {
    let key =
        key(table.style, name).ok_or_else(|| walk.shape("the key is not a RON field name"))?;
    let (Some(first), Some(last)) = (table.entries.first(), table.entries.last()) else {
        return add_first(walk, table, &key, value);
    };
    let layout = walk.layout;
    let newline = layout.newline();
    let indent = layout.indent(last.start);
    let entry = format!("{key}: {}", render(walk, value, indent)?);
    let after = last.end(&walk.structure);
    let mut splices = Splices::default();

    if !layout.text[table.head.end..first.start].contains('\n') {
        match last.comma {
            Some(_) => splices.insert(after, format!(" {entry},")),
            None => splices.insert(after, format!(", {entry}")),
        }

        return Ok(splices);
    }

    let at = layout.line_break(after).unwrap_or(after);

    match last.comma {
        Some(_) => splices.insert(at, format!("{newline}{indent}{entry},")),
        None => {
            splices.insert(after, ",");
            splices.insert(at, format!("{newline}{indent}{entry}"));
        }
    }

    Ok(splices)
}

/// Adds the first entry of an empty map (a struct is never empty), one level deeper than the
/// line that opens it.
fn add_first(
    walk: &Walk<'_>,
    table: &Table,
    key: &str,
    value: &ConfigValue,
) -> Result<Splices, WriteError> {
    let layout = walk.layout;
    let newline = layout.newline();
    let outer = layout.indent(table.head.start);
    let inner = format!("{outer}{INDENT}");
    let entry = format!("{newline}{inner}{key}: {},", render(walk, value, &inner)?);
    let between = table.head.end..table.close.start;
    let mut splices = Splices::default();

    if layout.text[between.clone()].trim().is_empty() {
        splices.replace(between, format!("{entry}{newline}{outer}"));
    } else {
        splices.insert(table.head.end, entry);
    }

    Ok(splices)
}

/// How a table of `style` writes the key `name`: a field identifier, raw (`r#name`) when
/// `name` is not a plain one, or a quoted map key. `None` for a name no field can have.
fn key(style: Style, name: &str) -> Option<String> {
    let plain =
        name.chars().next().is_some_and(is_ident_start) && name.chars().all(is_ident_continue);

    match style {
        Style::Map => ron::to_string(name).ok(),
        Style::Struct if plain => Some(name.to_string()),
        Style::Struct if !name.is_empty() && name.chars().all(is_raw_ident_char) => {
            Some(format!("r#{name}"))
        }
        Style::Struct => None,
    }
}
