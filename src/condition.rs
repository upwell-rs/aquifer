//! Fully rendered config subtrees.
//!
//! [`ConfigManager::resolve_raw`](crate::ConfigManager::resolve_raw) renders every placeholder
//! of a subtree into a [`ResolvedConfig`]. A framework evaluating conditions over raw config
//! paths resolves them up front, so its callbacks never touch resolvers or ambient process
//! state, and compares the rendered values to recognise an unchanged input across reloads.

use crate::resolve::{Resolve, ResolveCtx, render_str};
use crate::{ConfigStr, ConfigValue, ResolverChain, TemplateError, from_value};
use serde::de::DeserializeOwned;

/// A config subtree with every placeholder rendered, as supplied to condition callbacks.
///
/// Rendering keeps templated strings templated and turns literals and full placeholders into
/// literals, which both coerce from their rendered text, so deserializing a resolved subtree
/// coerces exactly like deserializing the source subtree. Values compare structurally,
/// which is how an unchanged raw input is recognised across reloads.
#[derive(Clone, PartialEq)]
pub struct ResolvedConfig(ConfigValue);

impl ResolvedConfig {
    /// Renders the subtree at `path` of `root`, or `None` when the path is absent.
    pub(crate) fn render(
        root: &ConfigValue,
        path: &str,
        resolvers: &ResolverChain,
    ) -> Result<Option<Self>, TemplateError> {
        let Some(subtree) = root.get_path(path) else {
            return Ok(None);
        };
        let mut ctx = ResolveCtx::new(root, resolvers);

        let rendered = render_value(subtree, &mut ctx)?;

        Ok(Some(Self(rendered)))
    }
}

impl ResolvedConfig {
    /// Deserializes the rendered subtree into `T`, coercing exactly like a config field.
    pub fn deserialize<T: DeserializeOwned>(&self) -> Result<T, TemplateError> {
        from_value(&self.0, &ResolverChain::empty())
    }
}

impl std::fmt::Debug for ResolvedConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ResolvedConfig(..)")
    }
}

fn render_value<R: Resolve>(
    value: &ConfigValue,
    ctx: &mut ResolveCtx<'_, R>,
) -> Result<ConfigValue, TemplateError> {
    let rendered = match value {
        ConfigValue::Str(text) => {
            ConfigValue::Str(ConfigStr::rendered(render_str(text, ctx)?, text.kind))
        }

        ConfigValue::Array(items) => ConfigValue::Array(
            items
                .iter()
                .map(|item| render_value(item, ctx))
                .collect::<Result<_, _>>()?,
        ),

        ConfigValue::Table(entries) => ConfigValue::Table(
            entries
                .iter()
                .map(|(key, item)| Ok((key.clone(), render_value(item, ctx)?)))
                .collect::<Result<_, TemplateError>>()?,
        ),

        ConfigValue::Null | ConfigValue::Bool(_) | ConfigValue::Int(_) | ConfigValue::Float(_) => {
            value.clone()
        }
    };

    Ok(rendered)
}

#[cfg(all(test, feature = "toml"))]
mod tests;
