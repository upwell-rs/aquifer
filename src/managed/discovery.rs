//! How a [`ConfigManager`](super::ConfigManager) finds its files: a plan the manager runs at
//! load and keeps, so that a reload repeats the search instead of replaying the files it
//! found. A profile file created after load is read and an optional file deleted since is
//! skipped, exactly as a fresh load would, while the profile selection stays as loaded.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::ConfigError;
use crate::format::FormatSet;
use crate::sources::engine::{self, Run, RunError};
use crate::sources::{Flow, Memory, Nothing, Phase, Plan, ProfilePlan, Requests, Round, Single};
use crate::{ConfigValue, ResolverChain};

/// How a manager reading with the format set `S` finds its tree.
pub(super) enum Discovery<S> {
    /// Nothing, for an empty manager.
    Nothing(Nothing),
    /// One in-memory document, parsed again at each reload.
    Memory(Single<Memory<S>>),
    /// A base and its profile files.
    Profiles(ProfilePlan),
}

impl<S> Clone for Discovery<S> {
    fn clone(&self) -> Self {
        match self {
            Self::Nothing(plan) => Self::Nothing(*plan),
            Self::Memory(plan) => Self::Memory(plan.clone()),
            Self::Profiles(plan) => Self::Profiles(plan.clone()),
        }
    }
}

impl<S: FormatSet> Plan<S> for Discovery<S> {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        match self {
            Self::Nothing(plan) => plan.round(round, requests),
            Self::Memory(plan) => plan.round(round, requests),
            Self::Profiles(plan) => plan.round(round, requests),
        }
    }
}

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
    } = engine::run::<S, P>(plan, phase, resolvers).map_err(legacy_error)?;
    let sources = origins
        .iter()
        .filter_map(|origin| origin.path())
        .map(Path::to_path_buf)
        .collect();

    Ok((Discovered { root, sources }, plan))
}

/// Maps a run failure onto today's public errors: an absent required file fails as the read
/// of a missing file did.
fn legacy_error(error: RunError) -> ConfigError {
    match error {
        RunError::Config(error) => error,

        RunError::Missing(origin) => ConfigError::Io {
            path: origin
                .path()
                .map_or_else(|| PathBuf::from(origin.to_string()), Path::to_path_buf),
            source: ErrorKind::NotFound.into(),
        },

        RunError::RoundLimit { limit } => {
            unreachable!(
                "the legacy plans finish within two rounds, far below the limit of {limit}"
            )
        }

        RunError::UnknownProbe => unreachable!("the legacy plans layer only their own pushes"),
    }
}

#[cfg(test)]
mod tests;
