//! Building a manager: the empty and in-memory constructors, and the re-read a reload runs.

use super::ConfigManager;
use super::tree::seed_defaults_into;
use crate::ResolverChain;
use crate::format::ConfigFormats;
use crate::managed::discovery::{self, Discovered};
use crate::managed::{BaseLayer, ConfigError, ConfigOverlay};
use crate::sources::engine::Failed;
#[cfg(feature = "write")]
use crate::sources::write::ReadOverride;
use crate::sources::{BoxedPlan, Memory, Nothing, Phase};

impl<S: ConfigFormats> ConfigManager<S> {
    /// An empty configuration, for applications that bind no config. Reads no files but retains
    /// environment placeholder resolution; replace the resolver chain for deterministic tests.
    pub fn empty() -> Self {
        Self::loaded(
            Discovered::empty(),
            BoxedPlan::new(Nothing),
            ResolverChain::env_default(),
            None,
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

    /// A manager over what a load read, keeping `plan` and `base` for reloads.
    pub(in crate::managed) fn loaded(
        discovered: Discovered,
        plan: BoxedPlan<S>,
        resolvers: ResolverChain,
        base: Option<BaseLayer>,
    ) -> Self {
        Self {
            root: discovered.root,
            resolvers,
            plan,
            sources: discovered.sources,
            watch: discovered.watch,
            #[cfg(feature = "write")]
            writable: discovered.writable,
            bindings: Vec::new(),
            base,
        }
    }

    /// Reads the configuration again the way it was loaded, over the same base, and rebuilds a
    /// fresh merged tree (defaults seeded), **without** adopting it. The stored plan runs again with the same
    /// set `S`, so a file created since is read and an optional file deleted since is skipped,
    /// exactly as a fresh load would, while state the plan froze at load (such as a profile
    /// selection) stays. A non-empty `overlay` merges above every source, before defaults fill
    /// the remaining gaps. Returns the new tree, for diffing, its origins and its hints; a
    /// failed run keeps the hints it reached, which a reloader watches.
    pub(crate) fn reread(&self, overlay: &ConfigOverlay) -> Result<Discovered, Failed> {
        let (discovered, _) = discovery::read::<S, _>(
            self.plan.clone(),
            Phase::Reload,
            &self.resolvers,
            self.base.as_ref(),
        )?;

        Ok(self.completed(discovered, overlay))
    }

    /// Like [`reread`](Self::reread), with `staged` in place of the disk for the source whose
    /// write target is its file: how an edit is validated before it is written.
    #[cfg(feature = "write")]
    pub(crate) fn reread_overriding(
        &self,
        overlay: &ConfigOverlay,
        staged: ReadOverride,
    ) -> Result<Discovered, Failed> {
        let (discovered, _) = discovery::read_overriding::<S, _>(
            self.plan.clone(),
            Phase::Reload,
            &self.resolvers,
            self.base.as_ref(),
            staged,
        )?;

        Ok(self.completed(discovered, overlay))
    }

    /// `discovered` with `overlay` merged above every source and the bound defaults seeded.
    fn completed(&self, mut discovered: Discovered, overlay: &ConfigOverlay) -> Discovered {
        overlay.apply(&mut discovered.root);
        seed_defaults_into(&mut discovered.root, &self.bindings);

        discovered
    }
}
