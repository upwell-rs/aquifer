//! Tree surgery: seeding defaults at a path and deep-merging layers.

use tracing::debug;

use crate::ConfigValue;
use crate::managed::ConfigBinding;

/// Seeds every bound type's [`DefaultSpec`] into `root` at its path. See
/// [`ConfigManager::seed_defaults`].
pub(super) fn seed_defaults_into(root: &mut ConfigValue, bindings: &[ConfigBinding]) {
    for binding in bindings {
        if binding.defaults.is_none() {
            continue;
        }

        let Some(node) = ensure_path_mut(root, &binding.path) else {
            continue;
        };

        if let Err(error) = binding.defaults.fill_missing(node) {
            // Defaults are compile-time literals, so this is unreachable for
            // macro-emitted specs; a hand-built spec with a malformed template lands here
            // and is left unseeded (the real error surfaces at the later typed read).
            debug!(
                target: "aquifer",
                path = %binding.path,
                %error,
                "skipping unseedable default",
            );
        }
    }
}

/// Navigates a dotted `path` through `root`, creating an empty table for each missing
/// segment, and returns a mutable reference to the node at that path. Returns `None` if a
/// segment traverses a non-table (a conflicting scalar/array already occupies the path).
pub(crate) fn ensure_path_mut<'a>(
    root: &'a mut ConfigValue,
    path: &str,
) -> Option<&'a mut ConfigValue> {
    let mut current = root;

    for segment in path.split('.') {
        let entries = match current {
            ConfigValue::Table(entries) => entries,
            _ => return None,
        };

        let index = match entries.iter().position(|(key, _)| key == segment) {
            Some(index) => index,

            None => {
                entries.push((segment.to_string(), ConfigValue::Table(Vec::new())));

                entries.len() - 1
            }
        };

        current = &mut entries[index].1;
    }

    Some(current)
}

/// Merges a source's whole `document` into `base`. A null one, such as an empty YAML file, holds
/// no setting and leaves `base` as it is; a null below a key still replaces.
pub(crate) fn merge_document(base: &mut ConfigValue, document: ConfigValue) {
    if !matches!(document, ConfigValue::Null) {
        merge_into(base, document);
    }
}

/// Deep-merges `overlay` into `base`: tables recurse key-by-key, every other value
/// (scalar or array) replaces the base value wholesale.
pub(crate) fn merge_into(base: &mut ConfigValue, overlay: ConfigValue) {
    let ConfigValue::Table(overlay_entries) = overlay else {
        *base = overlay;
        return;
    };

    let ConfigValue::Table(base_entries) = base else {
        *base = ConfigValue::Table(overlay_entries);
        return;
    };

    for (key, value) in overlay_entries {
        match base_entries.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => merge_into(&mut slot.1, value),
            None => base_entries.push((key, value)),
        }
    }
}
