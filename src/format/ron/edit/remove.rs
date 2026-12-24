//! Removing a key: deleting its entries and their separators, and the lines they leave empty.

use super::document::Walk;
use super::locate::{Style, Table};
use super::splice::Splices;
use crate::write::WriteError;

/// The splices that remove the walk's path, or `None` when the document does not hold it.
///
/// `parse` refuses a repeated key, so a document that opened holds each key once. A struct that
/// loses its every field becomes the empty map `{}`, because `ron` reads `()` as a unit and `Name()`
/// as an empty sequence, never as an empty table.
pub(super) fn plan(walk: &Walk<'_>) -> Result<Option<Splices>, WriteError> {
    let Some((last, parents)) = walk.path.split_last() else {
        return Ok(None);
    };
    let Some(root) = walk.root()? else {
        return Ok(None);
    };
    let Some(mut table) = walk.table(root)? else {
        return Ok(None);
    };

    for segment in parents {
        let Some(found) = table.entry(segment) else {
            return Ok(None);
        };
        let child = found.value;
        let Some(inner) = walk.table(child)? else {
            return Ok(None);
        };

        table = inner;
    }

    let doomed: Vec<usize> = (0..table.entries.len())
        .filter(|&index| table.entries[index].name == *last)
        .collect();

    if doomed.is_empty() {
        return Ok(None);
    }

    let mut splices = Splices::default();

    for &index in &doomed {
        delete_entry(walk, &table, index, &doomed, &mut splices);
    }

    if table.style == Style::Struct && doomed.len() == table.entries.len() {
        splices.replace(table.head.clone(), "{");
        splices.replace(table.close.clone(), "}");
    }

    Ok(Some(splices))
}

/// Deletes the entry at `index` of `table` with its separator: its own comma, or, for a last
/// entry without one, the comma of the last entry before it that stays. Lines left with
/// nothing on them go too, including a `//` comment after the entry on its line.
fn delete_entry(
    walk: &Walk<'_>,
    table: &Table,
    index: usize,
    doomed: &[usize],
    splices: &mut Splices,
) {
    let layout = walk.layout;
    let entry = &table.entries[index];
    let range = entry.start..entry.end(&walk.structure);
    let lines = layout.whole_lines(range.clone());
    let kept_comma = table.entries[..index]
        .iter()
        .enumerate()
        .rev()
        .find(|(before, _)| !doomed.contains(before))
        .and_then(|(_, before)| before.comma.clone());

    match (entry.comma.is_some(), kept_comma, lines) {
        (false, Some(comma), Some(lines)) => {
            splices.delete(comma);
            splices.delete(lines);
        }
        (false, Some(comma), None) => splices.delete(comma.start..range.end),
        (_, _, Some(lines)) => splices.delete(lines),
        (_, _, None) => splices.delete(range.start..layout.skip_spaces(range.end)),
    }
}
