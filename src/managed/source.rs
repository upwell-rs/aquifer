use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::de::DeserializeOwned;
use tracing::{debug, info, instrument, trace};

use crate::condition::ResolvedConfig;
use crate::resolve::{ResolveCtx, ResolvedDependency};
use crate::{ConfigValue, Resolver, ResolverChain, from_value_in};

use super::discovery::{Discovered, Discovery};
use super::{ConfigBinding, ConfigError, ConfigOverlay, ConfigProperties};

/// A parser from source text to the normalized config tree.
pub(super) type Parser = fn(&str) -> Result<ConfigValue, crate::TemplateError>;

/// The path reported for a document parsed by [`ConfigManager::from_str`].
const IN_MEMORY: &str = "<in-memory>";

/// Which automatic reload triggers a [`ConfigManager`] requests, beyond manual reloads. Pass
/// them to [`spawn_reload_triggers`](crate::spawn_reload_triggers) to start the matching
/// background tasks.
#[derive(Clone, Copy, Debug)]
pub struct ReloadTriggers {
    /// Reload on `SIGHUP` (Unix only).
    pub sighup: bool,
    /// Watch the config source files and reload on change (requires the `watch` feature).
    pub watch: bool,
    /// How long to coalesce a burst of file-change events before reloading.
    pub debounce: Duration,
}

impl Default for ReloadTriggers {
    fn default() -> Self {
        Self {
            sighup: false,
            watch: false,
            debounce: Duration::from_millis(250),
        }
    }
}

/// Which source format(s) a [`ConfigManager`] reads. Retained as runtime data so a
/// reload knows how to re-read even after the `Format` type is erased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatId {
    Toml,
    Yaml,
    Dynamic,
}

/// A config source format: the file extensions it owns (and their parsers), in
/// precedence order. The type parameter on [`ConfigManager`] is what makes
/// `ConfigManager<Toml>` only try `.toml` while `ConfigManager<Dynamic>` tries all.
pub trait Format: 'static {
    /// The runtime tag recorded on a manager built with this format.
    const ID: FormatId;

    /// The `(extension, parser)` pairs this format loads, highest precedence last
    /// (so later files override earlier on merge).
    fn parsers() -> Vec<(&'static str, Parser)>;
}

/// Reads only TOML (`application.toml`).
#[cfg(feature = "toml")]
pub struct Toml;

#[cfg(feature = "toml")]
impl Format for Toml {
    const ID: FormatId = FormatId::Toml;

    fn parsers() -> Vec<(&'static str, Parser)> {
        vec![("toml", crate::format::toml::from_str)]
    }
}

/// Reads only YAML (`application.yaml` / `.yml`).
#[cfg(feature = "yaml")]
pub struct Yaml;

#[cfg(feature = "yaml")]
impl Format for Yaml {
    const ID: FormatId = FormatId::Yaml;

    fn parsers() -> Vec<(&'static str, Parser)> {
        vec![
            ("yaml", crate::format::yaml::from_str),
            ("yml", crate::format::yaml::from_str),
        ]
    }
}

/// Reads every enabled format, letting the file extension decide the parser.
pub struct Dynamic;

impl Format for Dynamic {
    const ID: FormatId = FormatId::Dynamic;

    fn parsers() -> Vec<(&'static str, Parser)> {
        Vec::from([
            #[cfg(feature = "toml")]
            ("toml", crate::format::toml::from_str as Parser),
            #[cfg(feature = "yaml")]
            ("yaml", crate::format::yaml::from_str as Parser),
            #[cfg(feature = "yaml")]
            ("yml", crate::format::yaml::from_str as Parser),
        ])
    }
}

/// The merged configuration tree, owning the format it was read in.
///
/// The `Format` type optimizes *what gets loaded*; it is irrelevant once the tree is parsed,
/// so a [`Reloader`](crate::Reloader) holds the format-erased [`ConfigManager<Dynamic>`].
/// The original format is retained as runtime data ([`format`](Self::format)) so a reload
/// still knows how to re-read.
pub struct ConfigManager<F = Dynamic> {
    root: ConfigValue,
    resolvers: ResolverChain,
    format: FormatId,
    /// How the tree was read; a reload runs it again.
    discovery: Discovery,
    sources: Vec<PathBuf>,
    /// The config types registered at property paths, whose defaults are seeded into the
    /// tree so one path's default may reference another.
    bindings: Vec<ConfigBinding>,
    /// Which automatic reload triggers this manager requests (manual reload is always on).
    triggers: ReloadTriggers,
    _marker: PhantomData<F>,
}

impl<F: Format> ConfigManager<F> {
    /// An empty configuration, for applications that bind no config. Reads no files but retains
    /// environment placeholder resolution; replace the resolver chain for deterministic tests.
    pub fn empty() -> Self {
        Self::from_root(ConfigValue::Table(Vec::new()))
    }

    /// Parses one in-memory document in this format (the first parser wins for
    /// multi-extension formats). Handy for tests and embedded defaults. Fails with
    /// [`ConfigError::UnsupportedFormat`] when the format has no parser, as [`Dynamic`] has
    /// with no format feature enabled.
    ///
    /// Named `from_str` to read as `ConfigManager::<Toml>::from_str`; it is a typed,
    /// fallible constructor, not the `std::str::FromStr` trait method.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(text: &str) -> Result<Self, ConfigError> {
        let parsers = F::parsers();
        let Some((_, parse)) = parsers.first() else {
            return Err(ConfigError::UnsupportedFormat {
                path: PathBuf::from(IN_MEMORY),
            });
        };

        let root = parse(text).map_err(|source| ConfigError::Parse {
            path: PathBuf::from(IN_MEMORY),
            source,
        })?;

        Ok(Self::from_root(root))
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
        let active = resolve_profiles(profiles, &resolvers)?;

        Self::load_in_profiles(dir, &active, resolvers)
    }

    /// Loads base and profile files from `dir` without consulting `UPWELL_PROFILES`.
    ///
    /// This is the deterministic counterpart to [`load_in`](Self::load_in) used when a
    /// higher-precedence caller, such as the generated CLI, supplied the complete profile list.
    /// Placeholder substitution retains the default environment resolver.
    pub fn load_in_explicit(dir: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        Self::load_in_profiles(dir, profiles, ResolverChain::env_default())
    }

    /// Loads one exact base file followed by sibling `<stem>-<profile>.<ext>` overlays.
    ///
    /// The base file is required. Missing profile files are skipped, and the selected file
    /// extension must be supported by this manager's format.
    pub fn load_file(path: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        let discovery = Discovery::File {
            path: path.to_path_buf(),
            profiles: profiles.to_vec(),
        };

        Self::discover(discovery, ResolverChain::env_default())
    }

    fn load_in_profiles(
        dir: &Path,
        active: &[String],
        resolvers: ResolverChain,
    ) -> Result<Self, ConfigError> {
        let discovery = Discovery::Directory {
            dir: dir.to_path_buf(),
            profiles: active.to_vec(),
        };

        debug!(target: "aquifer", profiles = ?active, "loading config");

        let manager = Self::discover(discovery, resolvers)?;

        info!(target: "aquifer", sources = manager.sources.len(), profiles = active.len(), "config loaded");

        Ok(manager)
    }

    fn discover(discovery: Discovery, resolvers: ResolverChain) -> Result<Self, ConfigError> {
        let discovered = discovery.read(&F::parsers())?;

        Ok(Self::wrap_with_resolvers(discovered, discovery, resolvers))
    }

    fn from_root(root: ConfigValue) -> Self {
        let discovered = Discovered {
            root: root.clone(),
            sources: Vec::new(),
        };

        Self::wrap_with_resolvers(
            discovered,
            Discovery::Memory(root),
            ResolverChain::env_default(),
        )
    }

    fn wrap_with_resolvers(
        discovered: Discovered,
        discovery: Discovery,
        resolvers: ResolverChain,
    ) -> Self {
        Self {
            root: discovered.root,
            resolvers,
            format: F::ID,
            discovery,
            sources: discovered.sources,
            bindings: Vec::new(),
            triggers: ReloadTriggers::default(),
            _marker: PhantomData,
        }
    }
}

impl<F> ConfigManager<F> {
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
        self.get_config_in_with_snapshot::<T>(base, path)
            .map(|(value, _)| value)
    }

    /// Deserializes a binding and captures the placeholder values observed by that
    /// exact pass. A second resolution pass could observe different values from a
    /// mutable resolver, so the value and its dependency fingerprint stay together.
    pub(crate) fn get_config_in_with_snapshot<T: ConfigProperties>(
        &self,
        base: &ConfigValue,
        path: &str,
    ) -> Result<(T, ConfigSnapshot), ConfigError> {
        let (subtree, root) = Self::filled_root::<T>(base, path)?;

        let (value, resolved) =
            crate::de::from_value_in_with_dependencies(&root, &subtree, &self.resolvers).map_err(
                |source| ConfigError::Substitution {
                    path: path.to_string(),
                    source,
                },
            )?;

        trace!(target: "aquifer", "config subtree deserialized with defaults");

        Ok((
            value,
            ConfigSnapshot {
                raw: base.get_path(path).cloned(),
                resolved,
            },
        ))
    }

    /// The subtree at `path` with `T`'s defaults filled in, and `base` with that subtree in
    /// place. Placeholders of a `T` resolve against this root, so a default referencing a
    /// sibling (`addr = "${app.server.port}"` where `port` is itself only a default) resolves
    /// without relying on the manager having seeded it. Cross-*type* references additionally
    /// require those types to be registered with [`with_config`](Self::with_config).
    fn filled_root<T: ConfigProperties>(
        base: &ConfigValue,
        path: &str,
    ) -> Result<(ConfigValue, ConfigValue), ConfigError> {
        let defaults = T::DEFAULTS;
        let mut subtree = match base.get_path(path) {
            Some(node) => node.clone(),

            None => {
                if defaults.is_none() {
                    return Err(ConfigError::MissingPath {
                        path: path.to_string(),
                    });
                }

                ConfigValue::Table(Vec::new())
            }
        };

        defaults
            .fill_missing(&mut subtree)
            .map_err(|source| ConfigError::Substitution {
                path: path.to_string(),
                source,
            })?;

        let mut root = base.clone();

        if let Some(node) = ensure_path_mut(&mut root, path) {
            *node = subtree.clone();
        }

        Ok((subtree, root))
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

    /// The format this manager was read in (retained even after erasure, so reload
    /// knows how to re-read).
    pub fn format(&self) -> FormatId {
        self.format
    }

    /// The files this manager was loaded from, in merge order. A reload searches for them
    /// again, so a [`Reloader`](crate::Reloader) reports the files of its committed tree.
    pub fn sources(&self) -> &[PathBuf] {
        &self.sources
    }

    /// Erases the `Format` type, keeping the runtime format tag, sources, and bindings. A
    /// [`Reloader`](crate::Reloader) stores managers in this form, since the tree is already
    /// parsed.
    pub fn into_dynamic(self) -> ConfigManager<Dynamic> {
        ConfigManager {
            root: self.root,
            resolvers: self.resolvers,
            format: self.format,
            discovery: self.discovery,
            sources: self.sources,
            bindings: self.bindings,
            triggers: self.triggers,
            _marker: PhantomData,
        }
    }

    /// Reload the configuration on `SIGHUP` (Unix). Opt-in; manual reload is always
    /// available.
    pub fn reload_on_sighup(mut self) -> Self {
        self.triggers.sighup = true;

        self
    }

    /// Watch the config source files and reload on change. Requires the `watch` feature;
    /// without it the request is logged and ignored at startup.
    pub fn watch_config(mut self) -> Self {
        self.triggers.watch = true;

        self
    }

    /// How long to coalesce a burst of file-change events before reloading (default 250ms).
    pub fn config_reload_debounce(mut self, debounce: Duration) -> Self {
        self.triggers.debounce = debounce;

        self
    }

    /// The automatic reload triggers this manager requests.
    pub fn triggers(&self) -> ReloadTriggers {
        self.triggers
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
        let mut discovered = self.discovery.read(&parsers_for(self.format))?;

        overlay.apply(&mut discovered.root);
        seed_defaults_into(&mut discovered.root, &self.bindings);

        Ok(discovered)
    }

    /// The merged tree as loaded.
    pub(crate) fn root(&self) -> &ConfigValue {
        &self.root
    }
}

/// The dependency-aware view of one config binding at its last successful commit.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct ConfigSnapshot {
    raw: Option<ConfigValue>,
    resolved: Vec<ResolvedDependency>,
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

/// The `(extension, parser)` pairs for a runtime [`FormatId`] — the reload-time
/// counterpart of [`Format::parsers`], which is only reachable through the erased
/// `Format` type at load.
fn parsers_for(format: FormatId) -> Vec<(&'static str, Parser)> {
    match format {
        #[cfg(feature = "toml")]
        FormatId::Toml => Toml::parsers(),
        #[cfg(not(feature = "toml"))]
        FormatId::Toml => vec![],
        #[cfg(feature = "yaml")]
        FormatId::Yaml => Yaml::parsers(),
        #[cfg(not(feature = "yaml"))]
        FormatId::Yaml => vec![],
        FormatId::Dynamic => Dynamic::parsers(),
    }
}

/// Navigates a dotted `path` through `root`, creating an empty table for each missing
/// segment, and returns a mutable reference to the node at that path. Returns `None` if a
/// segment traverses a non-table (a conflicting scalar/array already occupies the path).
fn ensure_path_mut<'a>(root: &'a mut ConfigValue, path: &str) -> Option<&'a mut ConfigValue> {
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

/// Combines `UPWELL_PROFILES` (consulted first) with the explicitly supplied
/// profiles, preserving order.
fn resolve_profiles(
    explicit: &[String],
    resolvers: &ResolverChain,
) -> Result<Vec<String>, ConfigError> {
    let mut profiles = Vec::new();

    let ambient = resolvers
        .resolve("UPWELL_PROFILES")
        .map_err(|source| ConfigError::Provider {
            key: "UPWELL_PROFILES".to_string(),
            source,
        })?;

    if let Some(value) = ambient {
        let from_resolvers = value
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        profiles.extend(from_resolvers);
    }

    profiles.extend(explicit.iter().cloned());

    Ok(profiles)
}

/// Deep-merges `overlay` into `base`: tables recurse key-by-key, every other value
/// (scalar or array) replaces the base value wholesale.
pub(super) fn merge_into(base: &mut ConfigValue, overlay: ConfigValue) {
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
