use std::borrow::Cow;
use std::collections::HashMap;

use aquifer_value::lookup_path;

use crate::error::{TemplateError, TemplateErrorKind};
use crate::provider::ProviderError;
use crate::{ConfigStr, ConfigValue, Placeholder, Segment};

mod dependency;

pub(crate) use dependency::ResolvedDependency;

/// Maximum nesting depth for transitive placeholder resolution. Cycle detection
/// catches references that repeat; this caps a non-repeating *linear* chain so it
/// fails with a clear error instead of overflowing the stack.
const MAX_RESOLUTION_DEPTH: usize = 64;

/// Caps aggregate placeholder lookups across one complete configuration
/// deserialization. This bounds breadth as well as depth, preventing acyclic fan-out
/// across multiple fields from consuming unbounded CPU.
const MAX_DESERIALIZATION_RESOLUTION_STEPS: usize = 4_096;

/// Caps aggregate bytes appended across every template rendered by one complete
/// configuration deserialization. Accounting deliberately includes nested expansions
/// and separate fields, bounding total allocation work for the binding.
const MAX_DESERIALIZATION_RENDERED_BYTES: usize = 1_048_576;

/// Resolves a placeholder key to a raw string from one source (environment, an
/// in-memory overlay, ...).
///
/// Config-property-path resolution is deliberately *not* a `Resolver`: it must read
/// the same tree being deserialized, so it is handled inside [`ResolveCtx`].
///
/// A resolver answers in one of three ways:
///
/// - `Ok(Some(value))`: the value for `key`.
/// - `Ok(None)`: this resolver has no value for `key`, so a [`ResolverChain`] moves on to the
///   next resolver and, if none answers, to a placeholder default.
/// - `Err(`[`ProviderError`]`)`: the resolver cannot answer. This is an error, never a
///   fallthrough: the chain stops and no default is used. In particular
///   [`ProviderError::NotFound`] means the resolver *owns* the key but its backing item is
///   gone, such as a deleted secret.
pub trait Resolver: Send + Sync {
    /// Returns the raw value for `key`, `Ok(None)` if this source has none, or a
    /// [`ProviderError`] if it owns the key but cannot answer.
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError>;
}

/// A set of resolvers consulted as one, which [`ResolveCtx`] reads placeholder keys through.
///
/// [`Resolver`] is one source; `Resolve` is the whole set, and every
/// [`Codec`](crate::Codec) receives it as a type parameter, so a read is dispatched statically
/// through the set's type. [`ResolverChain`] implements it. The answers mean what they mean for
/// a [`Resolver`]: a value, `Ok(None)` for no value (the placeholder's default applies), or a
/// [`ProviderError`] that fails the read.
pub trait Resolve {
    /// Returns the raw value for `key`, `Ok(None)` if no resolver in the set has one, or the
    /// [`ProviderError`] of a resolver that owns the key but cannot answer.
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError>;
}

/// Resolves keys from process environment variables.
pub struct EnvResolver;

impl Resolver for EnvResolver {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Ok(std::env::var(key).ok().map(Cow::Owned))
    }
}

/// An explicit in-memory overlay, primarily for deterministic, env-free tests.
pub struct MapResolver(pub HashMap<String, String>);

impl Resolver for MapResolver {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Ok(self.0.get(key).map(|value| Cow::Borrowed(value.as_str())))
    }
}

/// An ordered set of resolvers, consulted left to right.
pub struct ResolverChain(pub Vec<Box<dyn Resolver>>);

impl ResolverChain {
    /// An empty chain that never consults ambient process state.
    pub fn empty() -> Self {
        Self(Vec::new())
    }

    /// The default chain: environment variables only.
    pub fn env_default() -> Self {
        Self(vec![Box::new(EnvResolver)])
    }

    /// The first resolver in the chain that has a value for `key`.
    ///
    /// `Ok(None)` moves on to the next resolver. An `Err` stops the chain and propagates
    /// (fail closed): later resolvers are not consulted.
    pub fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        for resolver in &self.0 {
            if let Some(value) = resolver.resolve(key)? {
                return Ok(Some(value));
            }
        }

        Ok(None)
    }
}

impl Resolve for ResolverChain {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        ResolverChain::resolve(self, key)
    }
}

/// Per-deserialization resolution context: the root tree (for property-path
/// references), resolver chain, aggregate work counters, and an in-flight key stack.
///
/// Holds only borrows plus a small stack, so constructing one per deserialization
/// (including per hot-reload) is cheap and side-effect-free. Every
/// [`ConfigReader`](crate::ConfigReader) of one read, and the serde bridge under it, shares one
/// context, so the budgets, cycle detection and the record of resolved placeholders span the
/// whole read. `R` is the resolver set.
pub struct ResolveCtx<'cfg, R> {
    root: &'cfg ConfigValue,
    resolvers: &'cfg R,
    in_flight: Vec<String>,
    resolution_steps: usize,
    rendered_bytes: usize,
    resolved_dependencies: Vec<ResolvedDependency>,
}

impl<'cfg, R: Resolve> ResolveCtx<'cfg, R> {
    /// Creates a context over a root tree and resolver set.
    pub fn new(root: &'cfg ConfigValue, resolvers: &'cfg R) -> Self {
        Self {
            root,
            resolvers,
            in_flight: Vec::new(),
            resolution_steps: 0,
            rendered_bytes: 0,
            resolved_dependencies: Vec::new(),
        }
    }

    pub(crate) fn into_resolved_dependencies(self) -> Vec<ResolvedDependency> {
        self.resolved_dependencies
    }

    /// Records that `placeholder` resolved to `value`, keeping only a hash of the value.
    fn record_resolved(&mut self, placeholder: &Placeholder, value: &str) {
        self.resolved_dependencies
            .push(ResolvedDependency::new(placeholder, value));
    }

    fn consume_step(&mut self) -> Result<(), TemplateError> {
        self.resolution_steps = self.resolution_steps.saturating_add(1);

        if self.resolution_steps > MAX_DESERIALIZATION_RESOLUTION_STEPS {
            return Err(TemplateErrorKind::ResolutionBudgetExceeded {
                limit: MAX_DESERIALIZATION_RESOLUTION_STEPS,
            }
            .into());
        }

        Ok(())
    }

    fn consume_bytes(&mut self, bytes: usize) -> Result<(), TemplateError> {
        self.rendered_bytes = self.rendered_bytes.saturating_add(bytes);

        if self.rendered_bytes > MAX_DESERIALIZATION_RENDERED_BYTES {
            return Err(TemplateErrorKind::RenderedOutputTooLarge {
                limit: MAX_DESERIALIZATION_RENDERED_BYTES,
            }
            .into());
        }

        Ok(())
    }

    /// Resolves one placeholder to its raw string, applying cycle detection, the
    /// namespace (`@`) / dotted-path / uppercase-heuristic precedence, the inline
    /// default, and finally a missing-value error.
    #[tracing::instrument(target = "aquifer", level = "trace", skip_all, fields(key = %p.key))]
    pub(crate) fn resolve_placeholder(&mut self, p: &Placeholder) -> Result<String, TemplateError> {
        self.consume_step()?;

        if self.in_flight.len() >= MAX_RESOLUTION_DEPTH {
            tracing::trace!(target: "aquifer", limit = MAX_RESOLUTION_DEPTH, "resolution depth exceeded");

            return Err(TemplateErrorKind::ResolutionDepthExceeded {
                limit: MAX_RESOLUTION_DEPTH,
            }
            .into());
        }

        if self.in_flight.iter().any(|key| key == &p.key) {
            tracing::trace!(target: "aquifer", chain = ?self.in_flight, "resolution cycle detected");

            return Err(TemplateErrorKind::ResolutionCycle {
                chain: self.in_flight.clone(),
                key: p.key.clone(),
            }
            .into());
        }

        let is_namespace = p.key.starts_with('@');

        let resolved = if is_namespace {
            self.resolve_namespace(&p.key)?
        } else if p.key.contains('.') {
            self.resolve_path_then_env(&p.key)?
        } else if is_screaming(&p.key) {
            self.resolve_env_then_path(&p.key)?
        } else {
            self.resolve_path_then_env(&p.key)?
        };

        if let Some(value) = resolved {
            tracing::trace!(target: "aquifer", "placeholder resolved");
            self.record_resolved(p, &value);

            return Ok(value);
        }

        if let Some(default) = &p.default {
            tracing::trace!(target: "aquifer", "placeholder fell back to inline default");
            self.record_resolved(p, default);

            return Ok(default.clone());
        }

        if is_namespace {
            tracing::trace!(target: "aquifer", "no resolver answered namespace placeholder");

            return Err(TemplateErrorKind::UnknownNamespaceKey { key: p.key.clone() }.into());
        }

        tracing::trace!(target: "aquifer", "no value for placeholder");

        Err(TemplateErrorKind::MissingPlaceholder { key: p.key.clone() }.into())
    }

    /// Resolves an `@`-prefixed namespace key (e.g. `@runtime`) against the resolver
    /// chain only.
    ///
    /// Namespace keys are reserved: they are never config-tree paths nor environment
    /// variables, so only the chain (where a host registers namespace resolvers such as
    /// the directories resolver) is consulted.
    fn resolve_namespace(&self, key: &str) -> Result<Option<String>, TemplateError> {
        Ok(self.resolve_chain(key)?.map(Cow::into_owned))
    }

    /// Consults the resolver chain, naming the placeholder key (never a value) on failure.
    fn resolve_chain(&self, key: &str) -> Result<Option<Cow<'cfg, str>>, TemplateError> {
        self.resolvers.resolve(key).map_err(|source| {
            TemplateErrorKind::Provider {
                key: key.to_string(),
                source,
            }
            .into()
        })
    }

    /// Config path first, then the resolver chain (env). Used for dotted keys and
    /// for single-segment keys that do not look like an env var.
    fn resolve_path_then_env(&mut self, key: &str) -> Result<Option<String>, TemplateError> {
        if let Some(value) = self.resolve_config_path(key)? {
            return Ok(Some(value));
        }

        Ok(self.resolve_chain(key)?.map(Cow::into_owned))
    }

    /// Resolver chain (env) first, then the config tree. Used for single-segment
    /// keys that look like an env var (SCREAMING_SNAKE_CASE).
    fn resolve_env_then_path(&mut self, key: &str) -> Result<Option<String>, TemplateError> {
        if let Some(value) = self.resolve_chain(key)? {
            return Ok(Some(value.into_owned()));
        }

        self.resolve_config_path(key)
    }

    /// Looks up `key` as a dotted path in the root tree and renders that node to a
    /// string, guarding against reference cycles. `None` when the path is absent.
    fn resolve_config_path(&mut self, key: &str) -> Result<Option<String>, TemplateError> {
        let node = match lookup_path(self.root, key) {
            Some(node) => node,
            None => return Ok(None),
        };

        self.in_flight.push(key.to_string());
        let rendered = render_node_as_string(node, self, key);
        self.in_flight.pop();

        rendered.map(Some)
    }
}

/// Renders a [`ConfigStr`] to a fully substituted string, resolving every
/// placeholder. This is the only path by which a templated/partial leaf produces a
/// value, and the depth-first point at which transitive references resolve.
pub(crate) fn render_str<R: Resolve>(
    s: &ConfigStr,
    ctx: &mut ResolveCtx<'_, R>,
) -> Result<String, TemplateError> {
    let mut out = String::new();

    for segment in s.segments() {
        match segment {
            Segment::Literal(text) => {
                ctx.consume_bytes(text.len())?;
                out.push_str(text);
            }

            Segment::Placeholder(p) => {
                let value = ctx.resolve_placeholder(p)?;

                ctx.consume_bytes(value.len())?;
                out.push_str(&value);
            }
        }
    }

    Ok(out)
}

/// Renders a referenced tree node to a string. Scalars format via `Display`; a
/// string leaf renders recursively (hence the cycle guard); arrays, tables, and null
/// cannot be spliced into a string and error as `NotStringRenderable`.
fn render_node_as_string<R: Resolve>(
    node: &ConfigValue,
    ctx: &mut ResolveCtx<'_, R>,
    key: &str,
) -> Result<String, TemplateError> {
    match node {
        ConfigValue::Str(s) => render_str(s, ctx),
        ConfigValue::Bool(b) => Ok(b.to_string()),
        ConfigValue::Int(n) => Ok(n.to_string()),
        ConfigValue::Float(f) => Ok(f.to_string()),

        ConfigValue::Null | ConfigValue::Array(_) | ConfigValue::Table(_) => {
            Err(TemplateErrorKind::NotStringRenderable {
                key: key.to_string(),
            }
            .into())
        }
    }
}

/// Whether a single-segment key looks like an environment variable: at least one
/// uppercase ASCII letter and no lowercase ones (SCREAMING_SNAKE_CASE).
fn is_screaming(key: &str) -> bool {
    let has_upper = key.chars().any(|c| c.is_ascii_uppercase());
    let has_lower = key.chars().any(|c| c.is_ascii_lowercase());

    has_upper && !has_lower
}

#[cfg(test)]
mod tests;
