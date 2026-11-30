//! What a [`ConfigManager`](super::ConfigManager) read: the tree, its origins and its watch
//! hints from one run of its plan. A load keeps the plan's final state, so a reload repeats the
//! search instead of replaying the files it found: a file created after load is read and an
//! optional file deleted since is skipped, exactly as a fresh load would.

use crate::format::FormatSet;
use crate::sources::engine::{self, Failed, Run};
use crate::sources::{Origin, Phase, Plan};
use crate::{ConfigValue, ResolverChain, WatchHint};

/// A tree read by a plan, the origin of each of its layers in merge order, and what to watch.
pub(crate) struct Discovered {
    pub(crate) root: ConfigValue,
    pub(crate) sources: Vec<Origin>,
    pub(crate) watch: Vec<WatchHint>,
}

/// Runs `plan` with the format set `S` and returns what it read with the plan's final
/// state. A failed run keeps the hints it reached.
pub(super) fn read<S: FormatSet, P: Plan<S>>(
    plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<(Discovered, P), Failed> {
    let Run {
        root,
        origins,
        watch,
        plan,
    } = engine::run::<S, P>(plan, phase, resolvers)?;

    Ok((
        Discovered {
            root,
            sources: origins,
            watch,
        },
        plan,
    ))
}

#[cfg(all(test, feature = "profiles"))]
mod tests;
