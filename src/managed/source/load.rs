//! Building a manager: the empty and in-memory constructors, the hidden legacy loaders, and
//! the re-read a reload runs.

use std::path::Path;

use tracing::instrument;

use super::ConfigManager;
use super::tree::seed_defaults_into;
use crate::format::FormatSet;
use crate::managed::discovery::{self, Discovered};
use crate::managed::{ConfigError, ConfigOverlay};
use crate::sources::engine::Failed;
use crate::sources::{
    BoxedPlan, FilePattern, Files, Memory, Nothing, Phase, ProfilePlan, Select, Selector,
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
            watch: Vec::new(),
        };

        Self::loaded(
            discovered,
            BoxedPlan::new(Nothing),
            ResolverChain::env_default(),
        )
    }

    /// Parses one in-memory document with the first format of the set. Handy for tests and
    /// embedded defaults; a reload parses it again. Fails with
    /// [`ConfigError::UnsupportedFormat`] when the set is empty, as [`Enabled`](crate::Enabled)
    /// is with no format feature enabled.
    ///
    /// Named `from_str` to read as `ConfigManager::<Toml>::from_str`; it is a typed,
    /// fallible constructor, not the `std::str::FromStr` trait method.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(text: &str) -> Result<Self, ConfigError> {
        ConfigManager::builder()
            .formats::<S>()
            .source(Memory::<S>::first(text))
            .load()
    }

    /// Loads `application.<ext>` and `application-<profile>.<ext>` from `dir` with the
    /// extensions of `S`, the profiles of `UPWELL_PROFILES` before `profiles`. Kept for upwell
    /// until its adapter builds the plan.
    #[doc(hidden)]
    #[instrument(target = "aquifer", level = "debug", skip(dir, profiles), fields(dir = %dir.display()))]
    pub fn load_in(dir: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        Self::load_in_with_resolvers(dir, profiles, ResolverChain::env_default())
    }

    /// [`load_in`](Self::load_in) with `resolvers` for `UPWELL_PROFILES` and placeholders.
    #[doc(hidden)]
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

        ConfigManager::builder()
            .formats::<S>()
            .resolvers(resolvers)
            .plan(profiles_plan(Files::new(dir, "application"), select))
            .load()
    }

    /// [`load_in`](Self::load_in) without consulting `UPWELL_PROFILES`.
    #[doc(hidden)]
    pub fn load_in_explicit(dir: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        let plan = profiles_plan(Files::new(dir, "application"), Select::given(profiles));

        ConfigManager::builder().formats::<S>().plan(plan).load()
    }

    /// Loads the required file `path`, parsed by the format of `S` claiming its extension, then
    /// its optional `<stem>-<profile>.<ext>` siblings.
    #[doc(hidden)]
    pub fn load_file(path: &Path, profiles: &[String]) -> Result<Self, ConfigError> {
        let plan = profiles_plan(Files::exact(path), Select::given(profiles));

        ConfigManager::builder().formats::<S>().plan(plan).load()
    }

    /// A manager over what a load read, keeping `plan` for reloads.
    pub(in crate::managed) fn loaded(
        discovered: Discovered,
        plan: BoxedPlan<S>,
        resolvers: ResolverChain,
    ) -> Self {
        Self {
            root: discovered.root,
            resolvers,
            plan,
            sources: discovered.sources,
            watch: discovered.watch,
            bindings: Vec::new(),
        }
    }

    /// Reads the configuration again the way it was loaded and rebuilds a fresh merged tree
    /// (defaults seeded), **without** adopting it. The stored plan runs again with the same
    /// set `S`, so a file created since is read and an optional file deleted since is skipped,
    /// exactly as a fresh load would, while state the plan froze at load (such as a profile
    /// selection) stays. A non-empty `overlay` merges above every source, before defaults fill
    /// the remaining gaps. Returns the new tree, for diffing, its origins and its hints; a
    /// failed run keeps the hints it reached, which a reloader watches.
    pub(crate) fn reread(&self, overlay: &ConfigOverlay) -> Result<Discovered, Failed> {
        let (mut discovered, _) =
            discovery::read::<S, _>(self.plan.clone(), Phase::Reload, &self.resolvers)?;

        overlay.apply(&mut discovered.root);
        seed_defaults_into(&mut discovered.root, &self.bindings);

        Ok(discovered)
    }
}
