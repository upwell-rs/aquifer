//! Where profile and environment names come from, and how selectors combine.

use std::borrow::Cow;

use super::super::plan::Round;
use crate::ConfigValue;
use crate::format::ConfigFormats;
use crate::managed::{ConfigError, ConfigErrorKind, SelectionError};

/// The key that reports a [`Selector::Given`] list in an error.
const GIVEN: &str = "<given>";

/// Where a selection comes from.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Selector {
    /// Names given by the caller, such as a CLI flag, used verbatim.
    Given(Vec<String>),
    /// A key looked up through the manager's resolver chain (the environment by default):
    /// comma-separated names, trimmed, empty entries dropped. A resolver failure is
    /// [`ConfigErrorKind::Provider`].
    Env(Cow<'static, str>),
    /// A property path read from the root file's own tree, not from a profile: a
    /// comma-separated string, trimmed like [`Env`](Self::Env), or an array of strings, used
    /// verbatim. Placeholders resolve against the root file and the resolver chain, and the
    /// key stays in the merged tree. It cannot select an environment.
    BaseKey(Cow<'static, str>),
}

/// How selectors combine. Selectors are listed highest priority first.
#[derive(Clone, Debug, Default)]
pub struct Select {
    selectors: Vec<Selector>,
    mode: Mode,
}

/// Whether one selector or every selector contributes.
#[derive(Clone, Copy, Debug, Default)]
enum Mode {
    /// The first selector that yields a name.
    #[default]
    First,
    /// Every selector, lower priority first.
    All,
}

/// One selected name, with the selector key and position that report it in an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Selected {
    pub(super) name: String,
    pub(super) key: Cow<'static, str>,
    pub(super) position: usize,
}

impl Select {
    /// The first selector that yields a non-empty list wins, such as #4's precedence
    /// `first([Given(cli), Env("APP_PROFILES"), BaseKey("profiles")])`.
    pub fn first(selectors: impl IntoIterator<Item = Selector>) -> Self {
        Self::of(selectors, Mode::First)
    }

    /// Every selector contributes. Lower-priority names come first, so a profile from a
    /// higher-priority selector merges later and wins a clash.
    pub fn all(selectors: impl IntoIterator<Item = Selector>) -> Self {
        Self::of(selectors, Mode::All)
    }

    /// Exactly `names`: `first([Selector::Given(names)])`.
    pub fn given(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::first([Selector::Given(names.into_iter().map(Into::into).collect())])
    }

    /// The key of the first base-key selector, which needs the root file read first.
    pub(super) fn base_key(&self) -> Option<&str> {
        self.selectors.iter().find_map(|selector| match selector {
            Selector::BaseKey(key) => Some(key.as_ref()),
            _ => None,
        })
    }

    /// The selected names in merge order. `root` is the root file's own tree.
    pub(super) fn names<S: ConfigFormats>(
        &self,
        round: &Round<'_, S>,
        root: &ConfigValue,
    ) -> Result<Vec<Selected>, ConfigError> {
        let mut names = Vec::new();

        match self.mode {
            Mode::First => {
                for selector in &self.selectors {
                    names = selector.names(round, root)?;

                    if !names.is_empty() {
                        break;
                    }
                }
            }
            Mode::All => {
                for selector in self.selectors.iter().rev() {
                    names.extend(selector.names(round, root)?);
                }
            }
        }

        Ok(names)
    }

    fn of(selectors: impl IntoIterator<Item = Selector>, mode: Mode) -> Self {
        Self {
            selectors: selectors.into_iter().collect(),
            mode,
        }
    }
}

impl Selector {
    fn names<S: ConfigFormats>(
        &self,
        round: &Round<'_, S>,
        root: &ConfigValue,
    ) -> Result<Vec<Selected>, ConfigError> {
        match self {
            Self::Given(names) => Ok(verbatim(Cow::Borrowed(GIVEN), names.iter().cloned())),
            Self::Env(key) => Ok(match round.resolve(key)? {
                Some(listed) => split(key.clone(), &listed),
                None => Vec::new(),
            }),
            Self::BaseKey(key) => base_key(round, root, key.clone()),
        }
    }
}

impl Selected {
    /// `reason` as the error of the selector this name came from.
    pub(super) fn error(&self, reason: SelectionError) -> ConfigError {
        invalid(&self.key, reason)
    }
}

/// `reason` as the error of selector `key`.
pub(super) fn invalid(key: &str, reason: SelectionError) -> ConfigError {
    ConfigErrorKind::InvalidSelection {
        key: key.to_string(),
        reason,
    }
    .into()
}

/// Reads `key` from the root's own tree: a comma-separated string or an array of strings.
fn base_key<S: ConfigFormats>(
    round: &Round<'_, S>,
    root: &ConfigValue,
    key: Cow<'static, str>,
) -> Result<Vec<Selected>, ConfigError> {
    let is_text = |value: &ConfigValue| matches!(value, ConfigValue::Str(_));

    match root.get_path(&key) {
        None => Ok(Vec::new()),
        Some(ConfigValue::Str(_)) => {
            let listed: String = round.get(root, &key)?.unwrap_or_default();

            Ok(split(key, &listed))
        }
        Some(ConfigValue::Array(items)) if items.iter().all(is_text) => {
            let names: Vec<String> = round.get(root, &key)?.unwrap_or_default();

            Ok(verbatim(key, names))
        }
        Some(_) => Err(invalid(&key, SelectionError::NotAList)),
    }
}

/// Every name in order, as given.
fn verbatim(key: Cow<'static, str>, names: impl IntoIterator<Item = String>) -> Vec<Selected> {
    names
        .into_iter()
        .enumerate()
        .map(|(position, name)| Selected {
            name,
            key: key.clone(),
            position,
        })
        .collect()
}

/// The comma-separated entries of `listed`, trimmed, empty ones dropped; a position counts
/// every entry.
fn split(key: Cow<'static, str>, listed: &str) -> Vec<Selected> {
    listed
        .split(',')
        .map(str::trim)
        .enumerate()
        .filter(|(_, name)| !name.is_empty())
        .map(|(position, name)| Selected {
            name: name.to_string(),
            key: key.clone(),
            position,
        })
        .collect()
}
