//! A root file, optionally chosen by an environment, then the profiles selected beside it,
//! each above the files it includes.

mod graph;
mod select;

use std::borrow::Cow;
use std::fmt;
use std::mem;

use tracing::debug;

use self::graph::{Graph, Rules};
use self::select::{Selected, invalid};
use super::files::{Files, Inherit, Narrowing};
use super::pattern::FilePattern;
use super::plan::{Flow, Phase, Plan, Read, Requests, Round};
use crate::ConfigValue;
use crate::format::ConfigFormats;
use crate::managed::{ConfigError, SelectionError, merge_document};

pub use self::select::{Select, Selector};

/// How many levels of includes may sit below the root or a profile unless configured.
const DEFAULT_DEPTH: usize = 8;

/// The deepest [`ProfilePlan::include_depth`] takes: each level costs a round, and 32 levels
/// plus the plan's own rounds stay well inside the engine's round limit (64).
const MAX_INCLUDE_DEPTH: usize = 32;

/// A root file, then the optional files of each selected profile beside it, in selection
/// order, so a later profile wins a clash.
///
/// One [`FilePattern`] maps a profile name to its files against the root's directory and
/// base name: with `"{base}-{name}"`, profile `dev` of root `application` is
/// `application-dev.<ext>`. A profile with no file is skipped. Names must match
/// `[A-Za-z0-9_-][A-Za-z0-9_.-]*`; any other name fails the load with
/// [`ConfigErrorKind::InvalidSelection`](crate::ConfigErrorKind::InvalidSelection), as does a
/// profile whose files are the root's.
///
/// An [`environment`](Self::environment) replaces the root's base name, such as `dev.toml`
/// for `APP_ENV=dev`, and must have a file. The selection is made at load and kept by every
/// reload, which still repeats the file search, unless
/// [`reselect_on_reload`](Self::reselect_on_reload) is set.
///
/// The files are searched like the root, with its `N`: the run's format set by default, or
/// the set a [`Files::formats`] root narrows to, so the profiles of a `Files<Yaml>` root are
/// YAML files too, and so are the files they include.
///
/// With [`includes`](Self::includes), every loaded file may list other files under a key, by
/// name through the same pattern: `include = ["redis"]` in `dev.toml` with `"{base}.{name}"`
/// loads `dev.redis.<ext>`. An include is a dependency, merged below the file that lists it;
/// it must exist, and a cycle, including one back to the root, fails the load with
/// [`ConfigErrorKind::Include`](crate::ConfigErrorKind::Include). The root's group comes
/// first, then one group per profile, each the profile's include closure, so a file two
/// profiles include merges again in the later one's group. The key is removed from the merged
/// tree.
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
    includes: Option<Cow<'static, str>>,
    depth: usize,
    chosen: Chosen,
    /// The files of the run in progress.
    graph: Graph,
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
            includes: None,
            depth: DEFAULT_DEPTH,
            chosen: Chosen::default(),
            graph: Graph::default(),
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

    /// Honours the top-level `key` in every loaded file: a name or an array of names, each a
    /// dependency merged below that file. Placeholders in it resolve against the file and the
    /// resolver chain.
    #[must_use]
    pub fn includes(self, key: impl Into<Cow<'static, str>>) -> Self {
        Self {
            includes: Some(key.into()),
            ..self
        }
    }

    /// How many levels of includes may sit below the root or a profile: 8 by default, at
    /// most 32. A larger value is clamped to 32. Each level is read in a round of its own, so a
    /// depth of `d` takes about `d + 3` of the engine's 64 rounds; the clamp keeps every chain
    /// that is too deep failing with [`IncludeError::TooDeep`](crate::IncludeError::TooDeep)
    /// rather than [`ConfigErrorKind::RoundLimit`](crate::ConfigErrorKind::RoundLimit). One
    /// load includes at most 256 distinct files.
    #[must_use]
    pub fn include_depth(self, depth: usize) -> Self {
        Self {
            depth: depth.min(MAX_INCLUDE_DEPTH),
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

    /// Round 0: selects, then pushes the root and the profiles when nothing needs reading
    /// first. Otherwise it probes them, and later rounds follow what they include.
    fn start<S: ConfigFormats>(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.phase() == Phase::Load || self.reselect {
            self.chosen = self.select(round)?;
            debug!(target: "aquifer", selection = ?self.chosen, "loading config");
        }

        let root = self.root()?;
        let selected = self.chosen.profiles.as_deref();
        let profiles = selected
            .map(|selected| self.profile_files(&root, selected))
            .transpose()?;

        if let Some(profiles) = &profiles
            && self.chosen.environment.is_none()
            && self.includes.is_none()
        {
            root.request::<S>(requests)?;

            for files in profiles {
                files.request::<S>(requests)?;
            }

            return Ok(Flow::Done);
        }

        let mut graph = Graph::new::<S, N>(&root, requests)?;

        for files in profiles.into_iter().flatten() {
            graph.head::<S, N>(files, requests)?;
        }

        self.graph = graph;

        Ok(Flow::Continue)
    }

    /// Rounds 1 and up: take in what the last round probed and probe what it includes. Once
    /// nothing new is listed, layer every file in order.
    fn follow<S: ConfigFormats>(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        let mut graph = mem::take(&mut self.graph);
        let reads = graph.record(round);
        let by_base_key = round.index() == 1 && self.chosen.profiles.is_none();

        if round.index() == 1
            && let Some(environment) = &self.chosen.environment
            && graph.root_is_absent()
        {
            return Err(environment.error(SelectionError::NoFile));
        }

        if by_base_key {
            let names = self.profiles.names(round, &own_tree(round.previous()))?;

            self.chosen.profiles = Some(names);
        }

        let root = self.root()?;
        let rules = Rules {
            root: &root,
            pattern: &self.pattern,
            key: self.includes.as_deref(),
            depth: self.depth,
        };

        graph.follow(round, reads, &rules, requests)?;

        if by_base_key {
            let selected = self.chosen.profiles.as_deref().unwrap_or_default();

            for files in self.profile_files(&root, selected)? {
                graph.head::<S, N>(files, requests)?;
            }
        }

        if graph.is_growing() {
            self.graph = graph;

            return Ok(Flow::Continue);
        }

        for probe in graph.order()? {
            match rules.key {
                Some(key) => requests.layer_without(probe, key),
                None => requests.layer(probe),
            }
        }

        Ok(Flow::Done)
    }

    /// The environment, then the profiles unless a base key must wait for the root.
    fn select<S: ConfigFormats>(&self, round: &Round<'_, S>) -> Result<Chosen, ConfigError> {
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

    /// The root's files, renamed by the chosen environment, which keeps the root's write mark
    /// since it replaces the root.
    fn root(&self) -> Result<Cow<'_, Files<N>>, ConfigError> {
        let Some(environment) = &self.chosen.environment else {
            return Ok(Cow::Borrowed(&self.root));
        };

        let renamed = FilePattern::new("{name}").expect("the environment pattern is valid");

        self.root
            .profile(&renamed, &environment.name)
            .map(|selected| Cow::Owned(selected.marked_as(&self.root)))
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
            includes: self.includes.clone(),
            depth: self.depth,
            chosen: self.chosen.clone(),
            graph: self.graph.clone(),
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
            .field("includes", &self.includes)
            .field("depth", &self.depth)
            .field("chosen", &self.chosen)
            .field("graph", &self.graph)
            .finish()
    }
}

impl<S: ConfigFormats, N: Narrowing> Plan<S> for ProfilePlan<N> {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        match round.index() {
            0 => self.start(round, requests),
            _ => self.follow(round, requests),
        }
    }
}

/// The root file's own tree: its candidates as read, merged in search order.
fn own_tree(reads: &[Read]) -> ConfigValue {
    let mut tree = ConfigValue::Table(Vec::new());

    for value in reads.iter().filter_map(Read::value) {
        merge_document(&mut tree, value.clone());
    }

    tree
}

#[cfg(test)]
mod tests;
