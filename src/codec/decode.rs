//! The free functions that read a [`Codec`] out of a tree in one call.

use super::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::{ResolveCtx, ResolvedDependency, ResolverChain};
use crate::value::ConfigValue;

/// Decodes `T` from a [`ConfigValue`] tree, resolving placeholders through the resolver
/// chain.
///
/// Pure and re-runnable: it performs no I/O beyond what the resolvers do and never mutates
/// the tree, so a hot reload is simply "build a fresh tree and call this again".
///
/// ```
/// use std::collections::BTreeMap;
///
/// use aquifer::{ConfigValue, ResolverChain, decode};
///
/// let tree = ConfigValue::Table(vec![
///     ("port".to_string(), ConfigValue::parsed_str("${PORT:8080}")?),
///     ("host".to_string(), ConfigValue::parsed_str("localhost")?),
/// ]);
///
/// let ports: BTreeMap<String, String> = decode(&tree, &ResolverChain::empty())?;
///
/// assert_eq!(ports["port"], "8080");
/// # Ok::<(), aquifer::TemplateError>(())
/// ```
pub fn decode<T: Codec>(root: &ConfigValue, resolvers: &ResolverChain) -> Result<T, TemplateError> {
    decode_in(root, root, resolvers)
}

/// Like [`decode`], but decodes `value` (typically a subtree) while resolving placeholders
/// against `root` (the full tree).
///
/// Property-path placeholders such as `${app.server.port}` are absolute paths from the root,
/// so decoding the `app.server` subtree must still resolve them against the whole config, not
/// the subtree, where that path does not exist.
pub fn decode_in<T: Codec>(
    root: &ConfigValue,
    value: &ConfigValue,
    resolvers: &ResolverChain,
) -> Result<T, TemplateError> {
    decode_in_with_dependencies(root, value, resolvers).map(|(value, _)| value)
}

/// Decodes a value and returns the placeholder results observed by that exact pass. Reload
/// uses this to keep its committed dependency fingerprint synchronized with the `T` it
/// publishes, even for stateful resolvers.
pub(crate) fn decode_in_with_dependencies<T: Codec>(
    root: &ConfigValue,
    value: &ConfigValue,
    resolvers: &ResolverChain,
) -> Result<(T, Vec<ResolvedDependency>), TemplateError> {
    let mut ctx = ResolveCtx::new(root, resolvers);

    let value = T::decode(ConfigReader::new(value, &mut ctx))?;

    Ok((value, ctx.into_resolved_dependencies()))
}
