//! Building a manager: the empty and in-memory constructors, the directory and file loaders,
//! and the re-read a reload runs.

use std::marker::PhantomData;
use std::path::Path;

use tracing::{info, instrument};

use super::ConfigManager;
use super::tree::seed_defaults_into;
use crate::format::FormatSet;
use crate::managed::discovery::{self, Discovered, Discovery};
use crate::managed::{ConfigError, ConfigOverlay};
use crate::sources::{
    FilePattern, Files, Memory, Nothing, Phase, ProfilePlan, Select, Selector, Single,
};
use crate::{ConfigValue, ResolverChain};

/// The resolver key whose comma-separated names come before the explicit profiles of an
/// ambient directory load.
const PROFILES_KEY: &str = "UPWELL_PROFILES";

/// `root` with the profiles `select` picks, each named `<base>-<profile>` beside it.
fn profiles_plan(root: Files, select: Select) -> ProfilePlan {
    let pattern = FilePattern::new("{base}-{name}").expect("the profile pattern is valid");

    ProfilePlan::new(root, pattern).profiles(select)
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
            ResolverChain::env_default(),
        )
    }

    /// Parses one in-memory document with the first format of the set. Handy for tests and
    /// embedded defaults. Fails with [`ConfigError::UnsupportedFormat`] when the set is empty,
    /// as [`Enabled`](crate::Enabled) is with no format feature enabled.
    ///
    /// Named `from_str` to read as `ConfigManager::<Toml>::from_str`; it is a typed,
    /// fallible constructor, not the `std::str::FromStr` trait method.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(text: &str) -> Result<Self, ConfigError> {
        let document = Single(Memory::<S>::first(text));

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
        let select = Select::all([
            Selector::Given(profiles.to_vec()),
            Selector::Env(PROFILES_KEY.into()),
        ]);

        Self::load_in_profiles(
            profiles_plan(Files::new(dir, "application"), select),
            resolvers,
        )
    }

    /// Loads base and profile files from `dir` without consulting `UPWELL_PROFILES`.
    ///
    /// This is the deterministic counterpart to [`load_in`](Self::load_in) used when a
    /// higher-precedence caller, such as the generated CLI, supplied the complete profile list.
    /// Placeholder substitution retains the default environment resolver.
    pub fn load_in_explicit(dir: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        let plan = profiles_plan(Files::new(dir, "application"), Select::given(profiles));

        Self::load_in_profiles(plan, ResolverChain::env_default())
    }

    /// Loads one exact base file followed by sibling `<stem>-<profile>.<ext>` overlays.
    ///
    /// The base file is required. Missing profile files are skipped, and the selected file
    /// extension must be supported by this manager's format.
    pub fn load_file(path: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        let plan = Discovery::Profiles(profiles_plan(Files::exact(path), Select::given(profiles)));

        Self::discover(plan, ResolverChain::env_default())
    }

    fn load_in_profiles(plan: ProfilePlan, resolvers: ResolverChain) -> Result<Self, ConfigError> {
        let (discovered, plan) = discovery::read::<S, _>(plan, Phase::Load, &resolvers)?;

        info!(target: "aquifer", sources = discovered.sources.len(), profiles = plan.selected().len(), "config loaded");

        Ok(Self::wrap_with_resolvers(
            discovered,
            Discovery::Profiles(plan),
            resolvers,
        ))
    }

    /// Runs `plan` for the initial load and keeps its final state for reloads.
    fn discover(plan: Discovery<S>, resolvers: ResolverChain) -> Result<Self, ConfigError> {
        let (discovered, plan) = discovery::read::<S, _>(plan, Phase::Load, &resolvers)?;

        Ok(Self::wrap_with_resolvers(discovered, plan, resolvers))
    }

    fn wrap_with_resolvers(
        discovered: Discovered,
        discovery: Discovery<S>,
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
        let (mut discovered, _) =
            discovery::read::<S, _>(self.discovery.clone(), Phase::Reload, &self.resolvers)?;

        overlay.apply(&mut discovered.root);
        seed_defaults_into(&mut discovered.root, &self.bindings);

        Ok(discovered)
    }
}
