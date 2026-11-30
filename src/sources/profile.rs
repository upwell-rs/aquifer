//! A root file, optionally chosen by an environment, then the profiles selected beside it.

mod select;

use std::borrow::Cow;
use std::fmt;

use tracing::debug;

use self::select::{Selected, invalid};
use super::files::{Files, Inherit, Narrowing};
use super::pattern::FilePattern;
use super::plan::{Flow, Phase, Plan, Read, Requests, Round};
use crate::ConfigValue;
use crate::format::FormatSet;
use crate::managed::{ConfigError, SelectionError, merge_into};

pub use self::select::{Select, Selector};

/// A root file, then the optional files of each selected profile beside it, in selection
/// order, so a later profile wins a clash.
///
/// One [`FilePattern`] maps a profile name to its files against the root's directory and
/// base name: with `"{base}-{name}"`, profile `dev` of root `application` is
/// `application-dev.<ext>`. A profile with no file is skipped. Names must match
/// `[A-Za-z0-9_-][A-Za-z0-9_.-]*`; any other name fails the load with
/// [`ConfigError::InvalidSelection`], as does a profile whose files are the root's.
///
/// An [`environment`](Self::environment) replaces the root's base name, such as `dev.toml`
/// for `APP_ENV=dev`, and must have a file. The selection is made at load and kept by every
/// reload, which still repeats the file search, unless
/// [`reselect_on_reload`](Self::reselect_on_reload) is set.
///
/// The files are searched like the root, with its `N`: the run's format set by default, or
/// the set a [`Files::formats`] root narrows to, so the profiles of a `Files<Yaml>` root are
/// YAML files too.
///
/// ```
/// use aquifer::{ConfigManager, FilePattern, Files, ProfilePlan, Select, Selector};
///
/// let pattern = FilePattern::new("{base}-{name}")?;
/// let select = Select::first([
///     Selector::Given(vec!["dev".into()]),
///     Selector::Env("APP_PROFILES".into()),
///     Selector::BaseKey("profiles".into()),
/// ]);
///
/// let plan = ProfilePlan::new(Files::new("config", "application"), pattern).profiles(select);
/// let manager = ConfigManager::load(plan)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct ProfilePlan<N = Inherit> {
    root: Files<N>,
    pattern: FilePattern,
    environment: Select,
    profiles: Select,
    reselect: bool,
    chosen: Chosen,
}

/// What a run selected, kept from the load unless the plan selects again at reload.
#[derive(Clone, Debug, Default)]
struct Chosen {
    environment: Option<Selected>,
    /// `None` until the root is read, when a base key selects the profiles.
    profiles: Option<Vec<Selected>>,
}

impl<N: Narrowing> ProfilePlan<N> {
    /// The root alone; `pattern` maps profile names to files beside it. With nothing else
    /// configured it loads exactly what `root` loads.
    pub fn new(root: Files<N>, pattern: FilePattern) -> Self {
        Self {
            root,
            pattern,
            environment: Select::default(),
            profiles: Select::default(),
            reselect: false,
            chosen: Chosen::default(),
        }
    }

    /// Chooses the root's base name, in the root's directory and with its formats: the first
    /// selector that yields a name wins, and it must yield exactly one, which must have a
    /// file. A [`Selector::BaseKey`] cannot select it. Without a name, the root's own base is
    /// used.
    #[must_use]
    pub fn environment(self, selectors: impl IntoIterator<Item = Selector>) -> Self {
        Self {
            environment: Select::first(selectors),
            ..self
        }
    }

    /// Picks the profiles with `select`, in override order (a later profile wins).
    #[must_use]
    pub fn profiles(self, select: Select) -> Self {
        Self {
            profiles: select,
            ..self
        }
    }

    /// Selects the environment and the profiles again at every reload instead of keeping the
    /// load's selection.
    #[must_use]
    pub fn reselect_on_reload(self) -> Self {
        Self {
            reselect: true,
            ..self
        }
    }

    /// Round 0: selects, then pushes the root and the profiles, or probes the root when an
    /// environment must be checked or a base key read.
    fn start<S: FormatSet>(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.phase() == Phase::Load || self.reselect {
            self.chosen = self.select(round)?;
            debug!(target: "aquifer", selection = ?self.chosen, "loading config");
        }

        let root = self.root()?;

        let Some(selected) = self
            .chosen
            .profiles
            .as_deref()
            .filter(|_| self.chosen.environment.is_none())
        else {
            for file in root.files::<S>()? {
                requests.probe(file);
            }

            return Ok(Flow::Continue);
        };

        let profiles = self.profile_files(&root, selected)?;

        root.request::<S>(requests)?;

        for files in profiles {
            files.request::<S>(requests)?;
        }

        Ok(Flow::Done)
    }

    /// Round 1: checks the environment's file, selects by base key, then layers the root's
    /// probes and pushes the profiles.
    fn finish<S: FormatSet>(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        let reads = round.previous();

        if let Some(environment) = &self.chosen.environment
            && reads.iter().all(|read| read.value().is_none())
        {
            return Err(environment.error(SelectionError::NoFile));
        }

        if self.chosen.profiles.is_none() {
            self.chosen.profiles = Some(self.profiles.names(round, &own_tree(reads))?);
        }

        let root = self.root()?;
        let selected = self.chosen.profiles.as_deref().unwrap_or_default();
        let profiles = self.profile_files(&root, selected)?;

        for probe in reads.iter().filter_map(Read::probe) {
            requests.layer(probe);
        }

        for files in profiles {
            files.request::<S>(requests)?;
        }

        Ok(Flow::Done)
    }

    /// The environment, then the profiles unless a base key must wait for the root.
    fn select<S: FormatSet>(&self, round: &Round<'_, S>) -> Result<Chosen, ConfigError> {
        let unread = ConfigValue::Table(Vec::new());

        if let Some(key) = self.environment.base_key() {
            return Err(invalid(key, SelectionError::BaseKeyForEnvironment));
        }

        let mut environments = self.environment.names(round, &unread)?;

        if environments.len() > 1 {
            return Err(environments[0].error(SelectionError::MultipleEnvironments));
        }

        let profiles = match self.profiles.base_key() {
            Some(_) => None,
            None => Some(self.profiles.names(round, &unread)?),
        };

        Ok(Chosen {
            environment: environments.pop(),
            profiles,
        })
    }

    /// The root's files, renamed by the chosen environment.
    fn root(&self) -> Result<Cow<'_, Files<N>>, ConfigError> {
        let Some(environment) = &self.chosen.environment else {
            return Ok(Cow::Borrowed(&self.root));
        };

        let renamed = FilePattern::new("{name}").expect("the environment pattern is valid");

        self.root
            .profile(&renamed, &environment.name)
            .map(Cow::Owned)
            .map_err(|_| {
                environment.error(SelectionError::InvalidName {
                    position: environment.position,
                })
            })
    }

    /// The files of each selected profile beside `root`, in selection order.
    fn profile_files(
        &self,
        root: &Files<N>,
        selected: &[Selected],
    ) -> Result<Vec<Files<N>>, ConfigError> {
        selected
            .iter()
            .map(|profile| {
                let position = profile.position;
                let files = root
                    .profile(&self.pattern, &profile.name)
                    .map_err(|_| profile.error(SelectionError::InvalidName { position }))?;

                if files.base() == root.base() {
                    return Err(profile.error(SelectionError::RootFile { position }));
                }

                Ok(files)
            })
            .collect()
    }
}

impl<N> Clone for ProfilePlan<N> {
    fn clone(&self) -> Self {
        Self {
            root: self.root.clone(),
            pattern: self.pattern.clone(),
            environment: self.environment.clone(),
            profiles: self.profiles.clone(),
            reselect: self.reselect,
            chosen: self.chosen.clone(),
        }
    }
}

impl<N> fmt::Debug for ProfilePlan<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfilePlan")
            .field("root", &self.root)
            .field("pattern", &self.pattern)
            .field("environment", &self.environment)
            .field("profiles", &self.profiles)
            .field("reselect", &self.reselect)
            .field("chosen", &self.chosen)
            .finish()
    }
}

impl<S: FormatSet, N: Narrowing> Plan<S> for ProfilePlan<N> {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        match round.index() {
            0 => self.start(round, requests),
            _ => self.finish(round, requests),
        }
    }
}

/// The root file's own tree: its candidates as read, merged in search order.
fn own_tree(reads: &[Read]) -> ConfigValue {
    let mut tree = ConfigValue::Table(Vec::new());

    for value in reads.iter().filter_map(Read::value) {
        merge_into(&mut tree, value.clone());
    }

    tree
}

#[cfg(test)]
mod tests;
