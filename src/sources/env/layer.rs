//! Mapping variable names to paths and building the layer's tree.

use std::ffi::OsString;

use tracing::debug;

use crate::{ConfigStr, ConfigValue};

/// Why an environment layer cannot be built. Names variables, never their values.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EnvError {
    /// The name maps to a path with an empty segment, such as `APP___PORT`, `APP_PORT__` or the
    /// bare prefix.
    #[error("environment variable '{name}' has an empty path segment")]
    EmptySegment { name: String },

    /// `scalar` sets a value at a path that `nested` nests a key under, as `APP_SERVER` does
    /// for `APP_SERVER__PORT`.
    #[error("environment variable '{scalar}' sets a value where '{nested}' nests a key")]
    Conflict { scalar: String, nested: String },
}

/// A variable that belongs to the layer, by its full name.
struct Var {
    name: String,
    value: String,
}

/// A node of the layer while it is built, with the variable that created it.
enum Node {
    /// A value, set by the variable `name`.
    Leaf { name: String, value: String },
    /// A table, created by the first variable that nested under it.
    Table {
        name: String,
        entries: Vec<(String, Node)>,
    },
}

/// The tree of the variables of `vars` whose names start with `prefix`, nested on `separator`.
pub(super) fn build(
    prefix: &str,
    separator: &str,
    vars: impl Iterator<Item = (OsString, OsString)>,
) -> Result<ConfigValue, EnvError> {
    let mut vars: Vec<Var> = vars
        .filter_map(|(name, value)| utf8(prefix, name, value))
        .collect();
    let mut entries = Vec::new();

    vars.sort_by(|a, b| a.name.cmp(&b.name));

    for var in vars {
        let path =
            path(&var.name[prefix.len()..], separator).ok_or_else(|| EnvError::EmptySegment {
                name: var.name.clone(),
            })?;

        insert(&mut entries, &path, var)?;
    }

    Ok(table(entries))
}

/// The variable `name` as a [`Var`], when it has `prefix`; `None` when it has not, or when its
/// name or value is not UTF-8.
fn utf8(prefix: &str, name: OsString, value: OsString) -> Option<Var> {
    if !name.as_encoded_bytes().starts_with(prefix.as_bytes()) {
        return None;
    }

    let name = match name.into_string() {
        Ok(name) => name,
        Err(name) => {
            debug!(
                target: "aquifer",
                variable = %name.to_string_lossy(),
                "skipped an environment variable whose name is not UTF-8"
            );

            return None;
        }
    };

    let Ok(value) = value.into_string() else {
        debug!(
            target: "aquifer",
            variable = %name,
            "skipped an environment variable whose value is not UTF-8"
        );

        return None;
    };

    Some(Var { name, value })
}

/// The lowercased path segments of `rest`, a name without its prefix; `None` when one is
/// empty. An empty `separator` nests nothing.
fn path(rest: &str, separator: &str) -> Option<Vec<String>> {
    let segments: Vec<String> = if separator.is_empty() {
        vec![rest.to_lowercase()]
    } else {
        rest.split(separator).map(str::to_lowercase).collect()
    };

    if segments.iter().any(String::is_empty) {
        return None;
    }

    Some(segments)
}

/// Sets `var` at `path` under `entries`; a later variable replaces an earlier value.
fn insert(entries: &mut Vec<(String, Node)>, path: &[String], var: Var) -> Result<(), EnvError> {
    let (key, rest) = path.split_first().expect("a path has a segment");
    let slot = entries.iter().position(|(existing, _)| existing == key);

    let Some(index) = slot else {
        entries.push((key.clone(), fresh(rest, var)?));

        return Ok(());
    };

    match (&mut entries[index].1, rest.is_empty()) {
        (Node::Table { name, .. }, true) => Err(EnvError::Conflict {
            scalar: var.name,
            nested: name.clone(),
        }),

        (Node::Leaf { name, .. }, false) => Err(EnvError::Conflict {
            scalar: name.clone(),
            nested: var.name,
        }),

        (Node::Table { entries, .. }, false) => insert(entries, rest, var),

        (leaf @ Node::Leaf { .. }, true) => {
            *leaf = Node::Leaf {
                name: var.name,
                value: var.value,
            };

            Ok(())
        }
    }
}

/// The node `var` creates where nothing was: its value, or the tables down to it.
fn fresh(rest: &[String], var: Var) -> Result<Node, EnvError> {
    if rest.is_empty() {
        return Ok(Node::Leaf {
            name: var.name,
            value: var.value,
        });
    }

    let name = var.name.clone();
    let mut entries = Vec::new();

    insert(&mut entries, rest, var)?;

    Ok(Node::Table { name, entries })
}

/// The built `entries` as a table whose leaves are literal strings.
fn table(entries: Vec<(String, Node)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, node)| {
                let value = match node {
                    Node::Leaf { value, .. } => ConfigValue::Str(ConfigStr::literal(value)),
                    Node::Table { entries, .. } => table(entries),
                };

                (key, value)
            })
            .collect(),
    )
}
