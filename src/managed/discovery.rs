//! What a [`ConfigManager`](super::ConfigManager) read: the tree, its origins and its watch
//! hints from one run of its plan. A load keeps the plan's final state, so a reload repeats the
//! search instead of replaying the files it found: a file created after load is read and an
//! optional file deleted since is skipped, exactly as a fresh load would.

use super::BaseLayer;
use crate::format::ConfigFormats;
use crate::sources::engine::{self, Failed, Run};
#[cfg(feature = "write")]
use crate::sources::write::{Candidate, ReadOverride};
use crate::sources::{Origin, Phase, Plan};
use crate::{ConfigValue, ResolverChain, WatchHint};

/// A tree read by a plan, the origin of each of its layers in merge order, what to watch,
/// and the files it may write back to.
pub(crate) struct Discovered {
    pub(crate) root: ConfigValue,
    pub(crate) sources: Vec<Origin>,
    pub(crate) watch: Vec<WatchHint>,
    /// Every layered write target, present or absent, in merge order.
    #[cfg(feature = "write")]
    pub(crate) writable: Vec<Candidate>,
}

impl Discovered {
    /// What a plan that reads nothing discovers.
    pub(crate) fn empty() -> Self {
        Self {
            root: ConfigValue::Table(Vec::new()),
            sources: Vec::new(),
            watch: Vec::new(),
            #[cfg(feature = "write")]
            writable: Vec::new(),
        }
    }
}

/// Runs `plan` over `base` with the format set `S` and returns what it read with the plan's
/// final state. A failed run keeps the hints it reached.
pub(super) fn read<S: ConfigFormats, P: Plan<S>>(
    plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
    base: Option<&BaseLayer>,
) -> Result<(Discovered, P), Failed> {
    engine::run::<S, P>(plan, phase, resolvers, base).map(discovered)
}

/// Like [`read`], with `staged` in place of the disk for the source whose write target is
/// its file.
#[cfg(feature = "write")]
pub(super) fn read_overriding<S: ConfigFormats, P: Plan<S>>(
    plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
    base: Option<&BaseLayer>,
    staged: ReadOverride,
) -> Result<(Discovered, P), Failed> {
    engine::run_overriding::<S, P>(plan, phase, resolvers, base, staged).map(discovered)
}

/// What a run read, and the plan's final state.
fn discovered<P>(run: Run<P>) -> (Discovered, P) {
    let Run {
        root,
        origins,
        watch,
        #[cfg(feature = "write")]
        writable,
        plan,
    } = run;

    (
        Discovered {
            root,
            sources: origins,
            watch,
            #[cfg(feature = "write")]
            writable,
        },
        plan,
    )
}

#[cfg(all(test, feature = "profiles"))]
mod tests;
