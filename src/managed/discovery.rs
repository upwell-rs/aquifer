//! What a [`ConfigManager`](super::ConfigManager) read: the tree and its files from one run of
//! its plan. A load keeps the plan's final state, so a reload repeats the search instead of
//! replaying the files it found: a file created after load is read and an optional file
//! deleted since is skipped, exactly as a fresh load would.

use std::path::{Path, PathBuf};

use super::ConfigError;
use crate::format::FormatSet;
use crate::sources::engine::{self, Run};
use crate::sources::{Phase, Plan};
use crate::{ConfigValue, ResolverChain};

/// A tree read by a plan and the files it was read from, in merge order.
pub(crate) struct Discovered {
    pub(crate) root: ConfigValue,
    pub(crate) sources: Vec<PathBuf>,
}

/// Runs `plan` with the format set `S` and returns what it read with the plan's final
/// state.
pub(super) fn read<S: FormatSet, P: Plan<S>>(
    plan: P,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<(Discovered, P), ConfigError> {
    let Run {
        root,
        origins,
        plan,
    } = engine::run::<S, P>(plan, phase, resolvers)?;
    let sources = origins
        .iter()
        .filter_map(|origin| origin.path())
        .map(Path::to_path_buf)
        .collect();

    Ok((Discovered { root, sources }, plan))
}

#[cfg(test)]
mod tests;
