//! A root and its profiles: the plan the directory and file loaders run.

use std::borrow::Cow;

use tracing::{debug, warn};

use super::files::Files;
use super::pattern::FilePattern;
use super::plan::{Flow, Phase, Plan, Requests, Round};
use crate::format::FormatSet;
use crate::managed::ConfigError;

/// Where profile names come from.
#[derive(Clone, Debug)]
pub(crate) enum Selector {
    /// Exactly these names.
    Given(Vec<String>),
    /// The comma-separated names the resolver chain gives for this key, trimmed, empty
    /// entries dropped. A resolver failure is [`ConfigError::Provider`].
    Env(Cow<'static, str>),
}

/// The selectors that pick a run's profiles, highest priority first. Every selector
/// contributes; lower-priority names come first, so a higher-priority profile merges last.
#[derive(Clone, Debug, Default)]
pub(crate) struct Select {
    selectors: Vec<Selector>,
}

impl Select {
    /// The names of every selector, lower priority first.
    pub(crate) fn all(selectors: impl IntoIterator<Item = Selector>) -> Self {
        Self {
            selectors: selectors.into_iter().collect(),
        }
    }

    /// Exactly `names`.
    pub(crate) fn given(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::all([Selector::Given(names.into_iter().map(Into::into).collect())])
    }

    fn names<S: FormatSet>(&self, round: &Round<'_, S>) -> Result<Vec<String>, ConfigError> {
        let mut names = Vec::new();

        for selector in self.selectors.iter().rev() {
            match selector {
                Selector::Given(given) => names.extend(given.iter().cloned()),
                Selector::Env(key) => {
                    if let Some(value) = round.resolve(key)? {
                        let listed = value
                            .split(',')
                            .map(str::trim)
                            .filter(|name| !name.is_empty())
                            .map(str::to_string);

                        names.extend(listed);
                    }
                }
            }
        }

        Ok(names)
    }
}

/// A root, then the optional files of each selected profile beside it, in selection order.
///
/// Round 0 selects (at load only, so a reload keeps the load's selection) and requests the
/// root; round 1 requests the profiles. A profile name that is not a valid file name is
/// skipped with a warning.
#[derive(Clone, Debug)]
pub(crate) struct ProfilePlan {
    root: Files,
    pattern: FilePattern,
    select: Select,
    selected: Vec<String>,
}

impl ProfilePlan {
    /// `root` with no profiles; `pattern` names a profile's files beside the root's base.
    pub(crate) fn new(root: Files, pattern: FilePattern) -> Self {
        Self {
            root,
            pattern,
            select: Select::default(),
            selected: Vec::new(),
        }
    }

    /// Picks the profiles with `select`.
    pub(crate) fn profiles(self, select: Select) -> Self {
        Self { select, ..self }
    }

    /// The selected profiles, once a load has run.
    pub(crate) fn selected(&self) -> &[String] {
        &self.selected
    }

    fn request_profiles<S: FormatSet>(&self, requests: &mut Requests) -> Result<(), ConfigError> {
        for name in &self.selected {
            match self.root.profile(&self.pattern, name) {
                Ok(files) => files.request::<S>(requests)?,
                Err(invalid) => {
                    warn!(target: "aquifer", position = invalid.position, "skipping an invalid profile name");
                }
            }
        }

        Ok(())
    }
}

impl<S: FormatSet> Plan<S> for ProfilePlan {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.index() > 0 {
            self.request_profiles::<S>(requests)?;

            return Ok(Flow::Done);
        }

        if round.phase() == Phase::Load {
            self.selected = self.select.names(round)?;
            debug!(target: "aquifer", profiles = ?self.selected, "loading config");
        }

        self.root.request::<S>(requests)?;

        Ok(if self.selected.is_empty() {
            Flow::Done
        } else {
            Flow::Continue
        })
    }
}

#[cfg(test)]
mod tests;
