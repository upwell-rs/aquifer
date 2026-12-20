//! What a binding's committed value was deserialized from, so a reload can tell whether the
//! value changed. These need only the resolver chain, not the manager, so a reload binding
//! stages the same way whatever the manager's format set is.

use tracing::trace;

use super::base::check_base;
use super::source::ensure_path_mut;
use super::{Config, ConfigError, ConfigErrorKind};
use crate::codec::decode_in_with_dependencies;
use crate::resolve::{ResolveCtx, ResolvedDependency};
use crate::{ConfigValue, ResolverChain};

/// The dependency-aware view of one config binding at its last successful commit.
///
/// `raw` is the binding's unresolved subtree, a copy of part of the committed tree the
/// reloader keeps anyway. `resolved` holds each consumed placeholder with a keyed hash of its
/// value, never the value: a resolver's answer, often a credential, is not retained.
#[derive(Clone, Default, PartialEq)]
#[doc(hidden)]
pub struct ConfigSnapshot {
    raw: Option<ConfigValue>,
    resolved: Vec<ResolvedDependency>,
}

/// Deserializes a binding and captures a fingerprint of each placeholder value observed by
/// that exact pass. A second resolution pass could observe different values from a mutable
/// resolver, so the value and its dependency fingerprint stay together. The decoded value
/// then passes `T`'s [`validate`](Config::validate) hook, or the pass fails with
/// [`Invalid`](ConfigErrorKind::Invalid).
///
/// `defaults` is the manager's base tree, whose keys under `path` are checked against `T`
/// before anything is filled or read; `base` is the merged tree read from.
pub(crate) fn config_with_snapshot<T: Config>(
    resolvers: &ResolverChain,
    defaults: Option<&ConfigValue>,
    base: &ConfigValue,
    path: &str,
) -> Result<(T, ConfigSnapshot), ConfigError> {
    if let Some(defaults) = defaults {
        check_base::<T>(defaults, path)?;
    }

    let (subtree, root) = filled_root::<T>(base, path)?;

    let (value, resolved) =
        decode_in_with_dependencies::<T>(&root, &subtree, resolvers).map_err(|source| {
            if T::DEFAULTS.is_none() && base.get_path(path).is_none() {
                ConfigErrorKind::MissingPath {
                    path: path.to_string(),
                }
            } else {
                ConfigErrorKind::Substitution {
                    path: path.to_string(),
                    source,
                }
            }
        })?;

    trace!(target: "aquifer", "config subtree deserialized with defaults");

    value
        .validate()
        .map_err(|invalid| ConfigErrorKind::Invalid {
            path: path.to_string(),
            type_name: T::NAME,
            invalid: invalid.under(path),
        })?;

    Ok((
        value,
        ConfigSnapshot {
            raw: base.get_path(path).cloned(),
            resolved,
        },
    ))
}

/// The subtree at `path` with `T`'s defaults filled in, and `base` with that subtree in
/// place. An absent subtree starts as an empty table, so a type that serde can build from
/// nothing (all `Option` fields, say) binds; for a default-free type that cannot, the caller
/// reports `MissingPath`, while a type with defaults keeps its deserialization error, which
/// may name a default that failed to resolve.
///
/// Placeholders of a `T` resolve against this root, so a default referencing a sibling
/// (`addr = "${app.server.port}"` where `port` is itself only a default) resolves without
/// relying on the manager having seeded it. Cross-*type* references additionally
/// require those types to be registered with
/// [`with_config`](ConfigManager::with_config).
fn filled_root<T: Config>(
    base: &ConfigValue,
    path: &str,
) -> Result<(ConfigValue, ConfigValue), ConfigError> {
    let mut subtree = base
        .get_path(path)
        .cloned()
        .unwrap_or_else(|| ConfigValue::Table(Vec::new()));

    T::DEFAULTS
        .fill_missing(&mut subtree)
        .map_err(|source| ConfigErrorKind::Substitution {
            path: path.to_string(),
            source,
        })?;

    let mut root = base.clone();

    if let Some(node) = ensure_path_mut(&mut root, path) {
        *node = subtree.clone();
    }

    Ok((subtree, root))
}

/// Returns whether a candidate tree still matches the exact deserialization pass
/// that produced a committed binding. With an unchanged raw subtree, only the
/// placeholders actually consumed by serde are re-resolved. The base defaults are not checked
/// again: they are the manager's for good, and the committed pass checked them.
pub(crate) fn snapshot_matches<T: Config>(
    resolvers: &ResolverChain,
    base: &ConfigValue,
    path: &str,
    committed: &ConfigSnapshot,
) -> bool {
    if base.get_path(path) != committed.raw.as_ref() {
        return false;
    }

    // An identical raw subtree fills identically (`T::DEFAULTS` is a constant) and the
    // committed snapshot exists only because that fill succeeded, so a binding that
    // consumed no placeholder is unchanged without cloning the tree.
    if committed.resolved.is_empty() {
        return true;
    }

    let Ok((_, root)) = filled_root::<T>(base, path) else {
        return false;
    };
    let mut ctx = ResolveCtx::new(&root, resolvers);

    committed.resolved.iter().all(|dependency| {
        ctx.resolve_placeholder(&dependency.placeholder)
            .is_ok_and(|value| dependency.matches(&value))
    })
}

#[cfg(test)]
mod tests;
