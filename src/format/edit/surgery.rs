//! Setting and removing nodes of a tree by key path, shared by [`Rewrite`](super::Rewrite) and
//! the edit recorder's copy of the file's tree.

use crate::ConfigValue;
use crate::write::{WriteError, WriteErrorKind};

/// The first ancestor of `path` in `root` that is not a table, as the number of leading
/// segments that name it (`0` for the root), or `None` when every ancestor that exists is a
/// table.
pub(crate) fn non_table_ancestor(root: &ConfigValue, path: &[&str]) -> Option<usize> {
    let mut current = root;

    for (depth, segment) in path.iter().enumerate() {
        let ConfigValue::Table(entries) = current else {
            return Some(depth);
        };

        if depth + 1 == path.len() {
            break;
        }

        current = entry(entries, segment)?;
    }

    None
}

/// The node at `path` in `root`, the root itself for an empty path.
pub(crate) fn get<'a>(root: &'a ConfigValue, path: &[&str]) -> Option<&'a ConfigValue> {
    path.iter()
        .try_fold(root, |current, segment| match current {
            ConfigValue::Table(entries) => entry(entries, segment),
            _ => None,
        })
}

/// Sets the node at the non-empty `path` to `value`, creating missing tables. On an ancestor
/// that is not a table, nothing changes and the error is its depth, as
/// [`non_table_ancestor`] gives it.
pub(crate) fn set(root: &mut ConfigValue, path: &[&str], value: ConfigValue) -> Result<(), usize> {
    if let Some(depth) = non_table_ancestor(root, path) {
        return Err(depth);
    }

    let mut current = root;

    for (depth, segment) in path.iter().enumerate() {
        let ConfigValue::Table(entries) = current else {
            return Err(depth);
        };

        let index = match entries.iter().position(|(key, _)| key == segment) {
            Some(index) => index,
            None => {
                entries.push(((*segment).to_string(), ConfigValue::Table(Vec::new())));
                entries.len() - 1
            }
        };

        current = &mut entries[index].1;
    }

    *current = value;

    Ok(())
}

/// Removes the node at the non-empty `path`. `false` when `root` does not hold it.
pub(crate) fn remove(root: &mut ConfigValue, path: &[&str]) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };

    let parent = parents
        .iter()
        .try_fold(root, |current, segment| match current {
            ConfigValue::Table(entries) => entries
                .iter_mut()
                .find(|(key, _)| key == segment)
                .map(|(_, item)| item),
            _ => None,
        });
    let Some(ConfigValue::Table(entries)) = parent else {
        return false;
    };
    let before = entries.len();

    entries.retain(|(key, _)| key != last);

    entries.len() != before
}

/// `path` crosses a node that is not a table: the ancestor named by its first `depth` segments.
pub(crate) fn not_a_table(path: &[&str], depth: usize) -> WriteError {
    WriteErrorKind::NotATable {
        path: path.join("."),
        at: path[..depth].join("."),
    }
    .into()
}

/// An edit of the document root itself, which the preserving editors never replace: paths are
/// never empty.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "sonic-rs"
))]
pub(crate) fn root_replaced() -> WriteError {
    WriteErrorKind::Shape {
        path: String::new(),
        reason: "the document root is not replaced",
    }
    .into()
}

/// `value` under the keys of `path`, outermost first: what setting `path` in an empty table
/// writes there.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "sonic-rs"
))]
pub(crate) fn nest(path: &[&str], value: &ConfigValue) -> ConfigValue {
    path.iter().rev().fold(value.clone(), |inner, segment| {
        ConfigValue::Table(vec![((*segment).to_string(), inner)])
    })
}

fn entry<'a>(entries: &'a [(String, ConfigValue)], segment: &str) -> Option<&'a ConfigValue> {
    entries
        .iter()
        .find(|(key, _)| key == segment)
        .map(|(_, item)| item)
}
