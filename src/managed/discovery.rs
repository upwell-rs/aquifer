//! How a [`ConfigManager`](super::ConfigManager) finds its files: a plan the manager runs at
//! load and keeps, so that a reload repeats the search instead of replaying the files it
//! found. A profile file created after load is read and an optional file deleted since is
//! skipped, exactly as a fresh load would, while the profile selection stays as loaded.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tracing::debug;

use super::ConfigError;
use crate::format::FormatSet;
use crate::sources::engine::{self, Run, RunError};
use crate::sources::{File, Flow, Memory, Nothing, Phase, Plan, Requests, Round, Single};
use crate::{ConfigValue, ResolverChain};

/// The resolver key whose comma-separated names come before the explicit profiles of an
/// ambient directory load.
const PROFILES_KEY: &str = "UPWELL_PROFILES";

/// How a manager reading with the format set `S` finds its tree.
pub(super) enum Discovery<S> {
    /// Nothing, for an empty manager.
    Nothing(Nothing),
    /// One in-memory document, parsed again at each reload.
    Memory(Single<Memory<S>>),
    /// A base and its profile files.
    Files(Profiles),
}

impl<S> Clone for Discovery<S> {
    fn clone(&self) -> Self {
        match self {
            Self::Nothing(plan) => Self::Nothing(*plan),
            Self::Memory(plan) => Self::Memory(plan.clone()),
            Self::Files(plan) => Self::Files(plan.clone()),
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
            Self::Files(plan) => plan.round(round, requests),
        }
    }
}

/// A base, then each selected profile's files. Round 0 selects (at load only, so a reload
/// keeps the load's selection) and requests the base; round 1 requests the profiles.
#[derive(Clone)]
pub(super) struct Profiles {
    search: Search,
    selection: Selection,
    profiles: Vec<String>,
}

/// Where the base and the profile files are.
#[derive(Clone)]
enum Search {
    /// `application`, then each `application-<profile>` stem in the directory, every format's
    /// extension in order. Every file is optional.
    Directory(PathBuf),
    /// One required file, then its optional `<stem>-<profile>.<ext>` siblings.
    File(PathBuf),
}

/// Where the profile names come from.
#[derive(Clone)]
enum Selection {
    /// Exactly these names.
    Given(Vec<String>),
    /// [`PROFILES_KEY`] from the resolver chain, then these names.
    Ambient(Vec<String>),
}

impl Profiles {
    /// `dir` with the profiles of [`PROFILES_KEY`], then `explicit`.
    pub(super) fn ambient(dir: &Path, explicit: &[String]) -> Self {
        Self::new(
            Search::Directory(dir.to_path_buf()),
            Selection::Ambient(explicit.to_vec()),
        )
    }

    /// `dir` with exactly `profiles`.
    pub(super) fn given(dir: &Path, profiles: &[String]) -> Self {
        Self::new(
            Search::Directory(dir.to_path_buf()),
            Selection::Given(profiles.to_vec()),
        )
    }

    /// The exact file `path` with exactly `profiles`.
    pub(super) fn exact(path: &Path, profiles: &[String]) -> Self {
        Self::new(
            Search::File(path.to_path_buf()),
            Selection::Given(profiles.to_vec()),
        )
    }

    fn new(search: Search, selection: Selection) -> Self {
        Self {
            search,
            selection,
            profiles: Vec::new(),
        }
    }

    /// The selected profiles, once a load has run.
    pub(super) fn profiles(&self) -> &[String] {
        &self.profiles
    }
}

impl<S: FormatSet> Plan<S> for Profiles {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.index() > 0 {
            for profile in &self.profiles {
                self.search.request_profile::<S>(profile, requests)?;
            }

            return Ok(Flow::Done);
        }

        if round.phase() == Phase::Load {
            self.profiles = self.selection.select(round)?;
            debug!(target: "aquifer", profiles = ?self.profiles, "loading config");
        }

        self.search.request_base::<S>(requests)?;

        Ok(if self.profiles.is_empty() {
            Flow::Done
        } else {
            Flow::Continue
        })
    }
}

impl Selection {
    fn select<S: FormatSet>(&self, round: &Round<'_, S>) -> Result<Vec<String>, ConfigError> {
        let explicit = match self {
            Self::Given(names) => return Ok(names.clone()),
            Self::Ambient(explicit) => explicit,
        };
        let mut profiles = Vec::new();

        if let Some(value) = round.resolve(PROFILES_KEY)? {
            let ambient = value
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string);

            profiles.extend(ambient);
        }

        profiles.extend(explicit.iter().cloned());

        Ok(profiles)
    }
}

impl Search {
    fn request_base<S: FormatSet>(&self, requests: &mut Requests) -> Result<(), ConfigError> {
        match self {
            Self::Directory(dir) => request_stem::<S>(dir, "application", requests),

            Self::File(path) => {
                file_parts(path)?;
                requests.push(File::<S>::by_extension(path)?);

                Ok(())
            }
        }
    }

    fn request_profile<S: FormatSet>(
        &self,
        profile: &str,
        requests: &mut Requests,
    ) -> Result<(), ConfigError> {
        match self {
            Self::Directory(dir) => {
                request_stem::<S>(dir, &format!("application-{profile}"), requests)
            }

            Self::File(path) => {
                let (stem, extension) = file_parts(path)?;
                let parent = path.parent().unwrap_or_else(|| Path::new("."));
                let sibling = parent.join(format!("{stem}-{profile}.{extension}"));

                requests.push(File::<S>::by_extension(sibling)?.optional());

                Ok(())
            }
        }
    }
}

/// Requests every `stem.<ext>` file under `dir`, optional, one per extension of `S` in search
/// order, each parsed by the format of `S` that claims it.
fn request_stem<S: FormatSet>(
    dir: &Path,
    stem: &str,
    requests: &mut Requests,
) -> Result<(), ConfigError> {
    for extension in S::extensions() {
        requests.push(File::<S>::by_extension(dir.join(format!("{stem}.{extension}")))?.optional());
    }

    Ok(())
}

/// The UTF-8 stem and extension of an exact file, which its siblings are named after.
fn file_parts(path: &Path) -> Result<(&str, &str), ConfigError> {
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    let extension = path.extension().and_then(|extension| extension.to_str());

    match stem.zip(extension) {
        Some(parts) => Ok(parts),
        None => Err(ConfigError::UnsupportedFormat {
            path: path.to_path_buf(),
        }),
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
