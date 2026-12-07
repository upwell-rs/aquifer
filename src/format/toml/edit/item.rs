//! Config values as `toml_edit` items, written in the style of the table that holds them.

use toml_edit::{Array, ArrayOfTables, InlineTable, Item, Table, Value};

use crate::ConfigValue;
use crate::format::RenderErrorKind;

/// How a table that holds a new table writes it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    /// As a `[header]` table, below a standard table or the root.
    Header,
    /// As dotted keys (`a.b = 1`), below a dotted table.
    Dotted,
}

/// `value` as a new item of a table in `style`.
pub(super) fn new_item(value: &ConfigValue, style: Style) -> Result<Item, RenderErrorKind> {
    match value {
        ConfigValue::Table(entries) if style == Style::Header || !entries.is_empty() => {
            Ok(Item::Table(table(entries, style)?))
        }
        _ => Ok(Item::Value(inline(value)?)),
    }
}

/// `value` in place of `old`, written as `old` was: a table keeps its style, decoration and
/// place in the document, an array of tables stays one, and a value keeps the comments and
/// spacing around it.
pub(super) fn replacement(
    old: &Item,
    value: &ConfigValue,
    style: Style,
) -> Result<Item, RenderErrorKind> {
    match (old, value) {
        (Item::Table(old), ConfigValue::Table(entries)) => {
            let style = if old.is_dotted() {
                Style::Dotted
            } else {
                Style::Header
            };
            let mut new = table(entries, style)?;

            *new.decor_mut() = old.decor().clone();
            new.set_position(old.position());

            Ok(Item::Table(new))
        }
        (Item::ArrayOfTables(old), ConfigValue::Array(items)) if is_tables(items) => {
            Ok(Item::ArrayOfTables(array_of_tables(old, items)?))
        }
        (Item::Value(old), _) => {
            let mut new = inline(value)?;

            *new.decor_mut() = old.decor().clone();

            Ok(Item::Value(new))
        }
        _ => new_item(value, style),
    }
}

/// `value` as a value: a table becomes an inline table.
pub(super) fn inline(value: &ConfigValue) -> Result<Value, RenderErrorKind> {
    let converted = match value {
        ConfigValue::Null => return Err(RenderErrorKind::Null),
        ConfigValue::Bool(boolean) => Value::from(*boolean),
        ConfigValue::Int(int) => {
            let int =
                i64::try_from(*int).map_err(|_| RenderErrorKind::IntOutOfRange { range: "i64" })?;

            Value::from(int)
        }
        ConfigValue::Float(float) => Value::from(*float),
        ConfigValue::Str(text) => Value::from(text.to_source()),
        ConfigValue::Array(items) => {
            Value::Array(items.iter().map(inline).collect::<Result<Array, _>>()?)
        }
        ConfigValue::Table(entries) => Value::InlineTable(
            entries
                .iter()
                .map(|(key, item)| Ok((key.as_str(), inline(item)?)))
                .collect::<Result<InlineTable, _>>()?,
        ),
    };

    Ok(converted)
}

/// `entries` as a table in `style`. A header table holding only tables is implicit, so it
/// gets no header of its own.
fn table(entries: &[(String, ConfigValue)], style: Style) -> Result<Table, RenderErrorKind> {
    let mut table = Table::new();

    table.set_dotted(style == Style::Dotted);

    for (key, item) in entries {
        table.insert(key, new_item(item, style)?);
    }

    let only_tables = entries
        .iter()
        .all(|(_, item)| matches!(item, ConfigValue::Table(_)));

    table.set_implicit(style == Style::Header && !entries.is_empty() && only_tables);

    Ok(table)
}

/// Whether `items` is a non-empty array of tables, which an array of tables can hold.
fn is_tables(items: &[ConfigValue]) -> bool {
    !items.is_empty()
        && items
            .iter()
            .all(|item| matches!(item, ConfigValue::Table(_)))
}

/// `items`, all tables, as an array of tables, each keeping the decoration and place of the
/// table of `old` at its index.
fn array_of_tables(
    old: &ArrayOfTables,
    items: &[ConfigValue],
) -> Result<ArrayOfTables, RenderErrorKind> {
    let mut array = ArrayOfTables::new();

    for (index, item) in items.iter().enumerate() {
        let ConfigValue::Table(entries) = item else {
            continue;
        };
        let mut new = table(entries, Style::Header)?;

        if let Some(old) = old.get(index) {
            *new.decor_mut() = old.decor().clone();
            new.set_position(old.position());
        }

        array.push(new);
    }

    Ok(array)
}
