//! Building a manager: the empty and in-memory constructors, and the re-read a reload runs.

use super::ConfigManager;
use super::tree::seed_defaults_into;
use crate::format::FormatSet;
use crate::managed::discovery::{self, Discovered};
use crate::managed::{ConfigError, ConfigOverlay};
use crate::sources::engine::Failed;
use crate::sources::{BoxedPlan, Memory, Nothing, Phase};
use crate::{ConfigValue, ResolverChain};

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
    /// [`ConfigErrorKind::UnsupportedFormat`](crate::ConfigErrorKind::UnsupportedFormat) when
    /// the set is empty, as [`Enabled`](crate::Enabled) is with no format feature enabled.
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
