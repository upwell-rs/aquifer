use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use tracing::{debug, info, instrument, trace};

use crate::condition::ResolvedConfig;
use crate::format::{Enabled, FormatSet, Formats};
use crate::resolve::{ResolveCtx, ResolvedDependency};
use crate::sources::{IN_MEMORY, Memory, Nothing, Phase, Single};
use crate::{ConfigValue, Resolver, ResolverChain, from_value_in};

use super::discovery::{self, Discovered, Discovery, Profiles};
use super::{ConfigBinding, ConfigError, ConfigOverlay, ConfigProperties};

/// Every enabled format: an alias of [`Enabled`], kept until the manager loses its format
/// parameter.
pub type Dynamic = Enabled;

/// The merged configuration tree, read with the formats of the set `F`.
///
/// The set is a static choice: a file's format is found by recursing through `S`'s types,
/// and a [`Reloader`](crate::Reloader) keeps `S`, so a reload reads with the same set. By
/// default it is [`Enabled`], built from every active format feature. To pick a specific
/// format, name it: `ConfigManager<Toml>` reads TOML alone, whatever other format features a
/// dependency turns on. With a single format feature on, `ConfigManager` and
/// `ConfigManager<Toml>` are the same type.
pub struct ConfigManager<S = Enabled> {
    root: ConfigValue,
    resolvers: ResolverChain,
    /// How the tree was read; a reload runs it again.
    discovery: Discovery,
    sources: Vec<PathBuf>,
    /// The config types registered at property paths, whose defaults are seeded into the
    /// tree so one path's default may reference another.
    bindings: Vec<ConfigBinding>,
    /// A `fn` marker, so the manager is `Send` and `Sync` whatever the set's types are.
    _marker: PhantomData<fn() -> S>,
}

impl<S: FormatSet> ConfigManager<S> {
    /// An empty configuration, for applications that bind no config. Reads no files but retains
    /// environment placeholder resolution; replace the resolver chain for deterministic tests.
    pub fn empty() -> Self {
        let discovered = Discovered {
            root: ConfigValue::Table(Vec::new()),
            sources: Vec::new(),
        };

        Self::wrap_with_resolvers(
            discovered,
            Discovery::Nothing(Nothing),
            Formats::of::<F>(),
            ResolverChain::env_default(),
        )
    }

    /// Parses one in-memory document with the first format of the set. Handy for tests and
    /// embedded defaults. Fails with [`ConfigError::UnsupportedFormat`] when the set is empty,
    /// as [`Enabled`] is with no format feature enabled.
    ///
    /// Named `from_str` to read as `ConfigManager::<Toml>::from_str`; it is a typed,
    /// fallible constructor, not the `std::str::FromStr` trait method.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(text: &str) -> Result<Self, ConfigError> {
        if F::LEN == 0 {
            return Err(ConfigError::UnsupportedFormat {
                path: PathBuf::from(IN_MEMORY),
            });
        }

        let document = Single(Memory::with_format(F::format(0), text));

        Self::discover(Discovery::Memory(document), ResolverChain::env_default())
    }

    /// Discovers and deep-merges config from the directory `dir`. The base `application.<ext>` underlies the per-profile overlays
    /// `application-<profile>.<ext>`, each overriding the previous. Profiles come from
    /// `UPWELL_PROFILES` (comma-separated) first, then `profiles`. A missing file is
    /// skipped; a malformed one is an error.
    #[instrument(target = "aquifer", level = "debug", skip(dir, profiles), fields(dir = %dir.display()))]
    pub fn load_in(dir: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        Self::load_in_with_resolvers(dir, profiles, ResolverChain::env_default())
    }

    /// Like [`load_in`](Self::load_in), but uses an explicit resolver chain for both
    /// `UPWELL_PROFILES` and later placeholder substitution.
    #[instrument(target = "aquifer", level = "debug", skip(dir, profiles, resolvers), fields(dir = %dir.display()))]
    pub fn load_in_with_resolvers(
        dir: &Path,
        profiles: &[String],
        resolvers: ResolverChain,
    ) -> Result<Self, ConfigError> {
        Self::load_in_profiles(Profiles::ambient(dir, profiles), resolvers)
    }

    /// Loads base and profile files from `dir` without consulting `UPWELL_PROFILES`.
    ///
    /// This is the deterministic counterpart to [`load_in`](Self::load_in) used when a
    /// higher-precedence caller, such as the generated CLI, supplied the complete profile list.
    /// Placeholder substitution retains the default environment resolver.
    pub fn load_in_explicit(dir: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        Self::load_in_profiles(Profiles::given(dir, profiles), ResolverChain::env_default())
    }

    /// Loads one exact base file followed by sibling `<stem>-<profile>.<ext>` overlays.
    ///
    /// The base file is required. Missing profile files are skipped, and the selected file
    /// extension must be supported by this manager's format.
    pub fn load_file(path: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        let plan = Discovery::Files(Profiles::exact(path, profiles));

        Self::discover(plan, ResolverChain::env_default())
    }

    fn load_in_profiles(plan: Profiles, resolvers: ResolverChain) -> Result<Self, ConfigError> {
        let formats = Formats::of::<F>();
        let (discovered, plan) = discovery::read(plan, Phase::Load, &formats, &resolvers)?;

        info!(target: "aquifer", sources = discovered.sources.len(), profiles = plan.profiles().len(), "config loaded");

        Ok(Self::wrap_with_resolvers(
            discovered,
            Discovery::Files(plan),
            formats,
            resolvers,
        ))
    }

    /// Runs `plan` for the initial load and keeps its final state for reloads.
    fn discover(plan: Discovery, resolvers: ResolverChain) -> Result<Self, ConfigError> {
        let formats = Formats::of::<F>();
        let (discovered, plan) = discovery::read(plan, Phase::Load, &formats, &resolvers)?;

        Ok(Self::wrap_with_resolvers(
            discovered, plan, formats, resolvers,
        ))
    }

    fn wrap_with_resolvers(
        discovered: Discovered,
        discovery: Discovery,
        resolvers: ResolverChain,
    ) -> Self {
        Self {
            root: discovered.root,
            resolvers,
            discovery,
            sources: discovered.sources,
            bindings: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// Reads the configuration again the way it was loaded and rebuilds a fresh merged tree
    /// (defaults seeded), **without** adopting it. The file search is repeated with the
    /// profile selection frozen at load, so a profile file created since is read and an
    /// optional file deleted since is skipped, exactly as a fresh load would. Merging from
    /// empty in the original order preserves precedence: if profile `b` changed, `c` still
    /// overrides `b` and `b` overrides `a`. A non-empty `overlay` merges above every source,
    /// before defaults fill the remaining gaps. Returns the new tree, for diffing, and its files.
    pub(crate) fn reread(&self, overlay: &ConfigOverlay) -> Result<Discovered, ConfigError> {
        let mut discovered = self.discovery.read::<S>()?;

        overlay.apply(&mut discovered.root);
        seed_defaults_into(&mut discovered.root, &self.bindings);

        Ok(discovered)
    }
}

impl<S> ConfigManager<S> {
    /// Deserializes the subtree at `path` into `T`, resolving `${...}` placeholders
    /// against the configured resolver chain and other config paths. The plain read for
    /// any `Deserialize` type; [`get_config`](Self::get_config) also fills defaults.
    #[instrument(target = "aquifer", level = "debug", skip(self))]
    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ConfigError> {
        self.get_in(&self.root, path)
    }

    /// [`get`](Self::get) against an explicit base tree rather than the manager's current
    /// `root`, so a reloader can read a candidate or committed tree it owns.
    pub(crate) fn get_in<T: DeserializeOwned>(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<T, ConfigError> {
        let subtree = base
            .get_path(path)
            .ok_or_else(|| ConfigError::MissingPath {
                path: path.to_string(),
            })?;

        // Deserialize the subtree, but resolve placeholders against the full tree so
        // absolute property-path references (`${app.server.port}`) still resolve.
        let value = from_value_in(base, subtree, &self.resolvers).map_err(|source| {
            ConfigError::Substitution {
                path: path.to_string(),
                source,
            }
        })?;

        trace!(target: "aquifer", "config subtree deserialized");

        Ok(value)
    }

    /// Renders the subtree at `path` for a component condition's raw `resolve` read,
    /// or `None` when the path is absent.
    pub fn resolve_raw(&self, path: &str) -> Result<Option<ResolvedConfig>, ConfigError> {
        self.resolve_raw_in(&self.root, path)
    }

    /// [`resolve_raw`](Self::resolve_raw) against an explicit base tree, so a reload can
    /// resolve raw condition inputs from its candidate tree before adopting it.
    pub(crate) fn resolve_raw_in(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<Option<ResolvedConfig>, ConfigError> {
        ResolvedConfig::render(base, path, &self.resolvers).map_err(|source| {
            ConfigError::Substitution {
                path: path.to_string(),
                source,
            }
        })
    }

    /// Like [`get`](Self::get), but for a [`ConfigProperties`] type: its `#[default = ".."]`
    /// field defaults are merged *under* the file values before deserializing, so a missing
    /// field falls back to its (possibly templated) default and resolves through the normal
    /// `${...}` pipeline.
    ///
    /// When the `path` subtree is absent and the type declares defaults, deserialization
    /// proceeds from an empty table so a fully-defaulted type still materializes; absent and
    /// default-free remains a [`MissingPath`](ConfigError::MissingPath) error, matching
    /// [`get`](Self::get).
    #[instrument(target = "aquifer", level = "debug", skip(self))]
    pub fn get_config<T: ConfigProperties>(&self, path: &str) -> Result<T, ConfigError> {
        self.get_config_in::<T>(&self.root, path)
    }

    /// [`get_config`](Self::get_config) against an explicit base tree rather than the
    /// manager's current `root`. The reload path uses this to deserialize a binding
    /// from a freshly re-read tree without first adopting it.
    pub(crate) fn get_config_in<T: ConfigProperties>(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<T, ConfigError> {
        config_with_snapshot::<T>(&self.resolvers, base, path).map(|(value, _)| value)
    }

    /// Replaces the chain consulted during placeholder substitution.
    pub fn with_resolvers(mut self, resolvers: ResolverChain) -> Self {
        self.resolvers = resolvers;

        self
    }

    /// Appends a [`Resolver`] to the chain consulted during placeholder substitution. Later
    /// resolvers are tried only when earlier resolvers have no value.
    pub fn with_resolver(mut self, resolver: Box<dyn Resolver>) -> Self {
        self.resolvers.0.push(resolver);

        self
    }

    /// Whether `path` resolves to a present subtree.
    pub fn contains(&self, path: &str) -> bool {
        self.root.get_path(path).is_some()
    }

    /// The files this manager was loaded from, in merge order. A reload searches for them
    /// again, so a [`Reloader`](crate::Reloader) reports the files of its committed tree.
    pub fn sources(&self) -> &[PathBuf] {
        &self.sources
    }

    /// Binds config type `T` to `path` (the explicit, multi-path counterpart to
    /// `#[config(path = "..")]`), then re-seeds defaults. The same type may be bound at
    /// several paths.
    pub fn with_config<T: ConfigProperties>(mut self, path: impl Into<String>) -> Self {
        self.push_binding(ConfigBinding::of::<T>(path));
        self.seed_defaults();

        self
    }

    /// Adds a pre-built binding (for a framework registering types it discovered), then
    /// re-seeds.
    pub fn register_binding(&mut self, binding: ConfigBinding) {
        self.push_binding(binding);
        self.seed_defaults();
    }

    /// Pushes a binding unless an identical one (same type at the same path) is already
    /// registered, so auto-discovering a manager that `main` already auto-discovered (or
    /// re-registering an explicit binding) does not double-bind. Distinct paths of the same
    /// type are kept (the multi-path case).
    fn push_binding(&mut self, binding: ConfigBinding) {
        let duplicate = self
            .bindings
            .iter()
            .any(|existing| existing.type_id == binding.type_id && existing.path == binding.path);

        if !duplicate {
            self.bindings.push(binding);
        }
    }

    /// The config bindings registered on this manager, in registration order.
    pub fn bindings(&self) -> &[ConfigBinding] {
        &self.bindings
    }

    /// Seeds every bound type's [`DefaultSpec`] into the tree at its path, creating the path
    /// if absent.
    ///
    /// Idempotent: defaults only fill *missing* leaves, so a file value always wins and
    /// re-seeding never clobbers. Seeding parses templates into string leaves without
    /// resolving them, so it is independent of the resolver chain (the `${@dir}` namespace
    /// need not be wired yet). After seeding, a default's `${a.b.c}` reference resolves
    /// because `a.b.c`'s own default is now present in the tree.
    fn seed_defaults(&mut self) {
        seed_defaults_into(&mut self.root, &self.bindings);
    }

    /// Returns whether a candidate tree still matches the exact deserialization pass
    /// that produced a committed binding. With an unchanged raw subtree, only the
    /// placeholders actually consumed by serde are re-resolved.
    pub(crate) fn snapshot_matches<T: ConfigProperties>(
        &self,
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

        let Ok((_, root)) = Self::filled_root::<T>(base, path) else {
            return false;
        };
        let mut ctx = ResolveCtx::new(&root, &self.resolvers);

        committed.resolved.iter().all(|dependency| {
            ctx.resolve_placeholder(&dependency.placeholder)
                .is_ok_and(|value| value == dependency.value)
        })
    }

    /// Reads the configuration again the way it was loaded and rebuilds a fresh merged tree
    /// (defaults seeded), **without** adopting it. The file search is repeated with the
    /// profile selection frozen at load, so a profile file created since is read and an
    /// optional file deleted since is skipped, exactly as a fresh load would. Merging from
    /// empty in the original order preserves precedence: if profile `b` changed, `c` still
    /// overrides `b` and `b` overrides `a`. A non-empty `overlay` merges above every source,
    /// before defaults fill the remaining gaps. Returns the new tree, for diffing, and its files.
    pub(crate) fn reread(&self, overlay: &ConfigOverlay) -> Result<Discovered, ConfigError> {
        let (mut discovered, _) = discovery::read(
            self.discovery.clone(),
            Phase::Reload,
            &self.formats,
            &self.resolvers,
        )?;

        overlay.apply(&mut discovered.root);
        seed_defaults_into(&mut discovered.root, &self.bindings);

        Ok(discovered)
    }

    /// The merged tree as loaded.
    pub(crate) fn root(&self) -> &ConfigValue {
        &self.root
    }

    /// The chain placeholders resolve against.
    pub(crate) fn resolvers(&self) -> &ResolverChain {
        &self.resolvers
    }
}

/// Seeds every bound type's [`DefaultSpec`] into `root` at its path. See
/// [`ConfigManager::seed_defaults`].
fn seed_defaults_into(root: &mut ConfigValue, bindings: &[ConfigBinding]) {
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
pub(super) fn ensure_path_mut<'a>(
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

#[cfg(test)]
mod tests;
