//! Writing a typed section back: only the leaves that differ from the committed value.

use aquifer_value::to_value;
use serde::Serialize;

use crate::format::{ConfigFormats, EditSet};
use crate::reload::Reloader;
use crate::write::{FileEdit, WriteError, WriteErrorKind, same_tree};
use crate::{ConfigPath, ConfigValue};

/// `value` serialized into a tree, every string a literal.
pub(crate) fn serialized<T: ConfigPath + Serialize>(value: &T) -> Result<ConfigValue, WriteError> {
    to_value(value).map_err(|_| {
        WriteErrorKind::Serialize {
            path: T::PATH.to_string(),
        }
        .into()
    })
}

/// The committed `T` at its path, read like [`ConfigManager::get_config`] (defaults filled,
/// placeholders resolved) and serialized like the value written over it. `None` when it can't
/// be read or serialized, so every leaf of the new value is written.
///
/// [`ConfigManager::get_config`]: crate::ConfigManager::get_config
pub(crate) fn committed<S: EditSet + ConfigFormats, T: ConfigPath + Serialize>(
    reloader: &Reloader<S>,
) -> Option<ConfigValue> {
    let state = reloader.shared.state.load();
    let committed = reloader
        .shared
        .manager
        .get_config_in::<T>(&state.root, T::PATH)
        .ok()?;

    to_value(&committed).ok()
}

/// Records on `file` the edits that make `path` hold `value`, against `committed`, the value
/// there now:
///
/// - a leaf equal to the committed one is not written, so a value from the environment, a
///   default or a resolved placeholder is never copied into the file;
/// - a table is compared key by key, and a key `value` no longer has is removed;
/// - a null is removed rather than written, since a format such as TOML has none;
/// - an array is compared and written whole.
pub(crate) fn record_changes(
    file: &mut FileEdit<'_>,
    path: &str,
    committed: Option<&ConfigValue>,
    value: &ConfigValue,
) -> Result<(), WriteError> {
    match value {
        ConfigValue::Table(entries) => {
            let committed = match committed {
                Some(ConfigValue::Table(committed)) => committed.as_slice(),
                _ => &[],
            };

            for (key, item) in entries {
                record_changes(file, &join(path, key), entry(committed, key), item)?;
            }

            for (key, _) in committed {
                if entry(entries, key).is_none() {
                    file.remove(&join(path, key))?;
                }
            }

            Ok(())
        }
        ConfigValue::Null => {
            if committed.is_some_and(|committed| *committed != ConfigValue::Null) {
                file.remove(path)?;
            }

            Ok(())
        }
        _ if committed.is_some_and(|committed| same_tree(committed, value)) => Ok(()),
        _ => file.set_value(path, value.clone()),
    }
}

/// `key` below the dotted `path`, or `key` alone below the root.
fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        return key.to_string();
    }

    format!("{path}.{key}")
}

fn entry<'a>(entries: &'a [(String, ConfigValue)], key: &str) -> Option<&'a ConfigValue> {
    entries
        .iter()
        .find(|(other, _)| other == key)
        .map(|(_, item)| item)
}
