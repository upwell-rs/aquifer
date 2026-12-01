//! Files on disk as a loading primitive: a search by base name, one named file beside a base,
//! or one exact file.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use super::origin::Presence;
use super::pattern::{FilePattern, InvalidName};
use super::plan::{Flow, Plan, Requests, Round};
use super::source::File;
use crate::format::FormatSet;
use crate::managed::ConfigError;

/// Config files found by name, as a one-round plan.
#[derive(Clone, Debug)]
pub(crate) struct Files {
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    /// Every `<dir>/<base>.<ext>`, in the formats' extension order, each optional.
    Search {
        dir: PathBuf,
        base: Cow<'static, str>,
    },
    /// One file whose format its extension picks.
    Exact { path: PathBuf, presence: Presence },
}

impl Files {
    /// Every `<dir>/<base>.<ext>` the formats claim, each optional.
    pub(crate) fn new(dir: impl Into<PathBuf>, base: impl Into<Cow<'static, str>>) -> Self {
        Self {
            kind: Kind::Search {
                dir: dir.into(),
                base: base.into(),
            },
        }
    }

    /// The files `pattern` names for `name` beside `base` in `dir`, searched like
    /// [`new`](Self::new). A `/` in the pattern's stem is a subdirectory of `dir`.
    pub(crate) fn named(
        dir: impl Into<PathBuf>,
        base: &str,
        pattern: &FilePattern,
        name: &str,
    ) -> Result<Self, InvalidName> {
        let stem = pattern.stem(base, name)?;
        let file = stem
            .file_name()
            .and_then(|file| file.to_str())
            .expect("a pattern stem ends in a UTF-8 file name")
            .to_owned();
        let dir = match stem.parent() {
            Some(parent) => dir.into().join(parent),
            None => dir.into(),
        };

        Ok(Self::new(dir, file))
    }

    /// One required file, parsed by the format its extension picks. A path without an
    /// extension a format claims fails with [`ConfigError::UnsupportedFormat`].
    pub(crate) fn exact(path: impl Into<PathBuf>) -> Self {
        Self {
            kind: Kind::Exact {
                path: path.into(),
                presence: Presence::Required,
            },
        }
    }

    /// The directory and base name profiles are named beside: a search's own, or an exact
    /// file's parent and stem (empty when the stem is not UTF-8).
    pub(crate) fn base(&self) -> (&Path, &str) {
        match &self.kind {
            Kind::Search { dir, base } => (dir, base),
            Kind::Exact { path, .. } => (
                path.parent().unwrap_or(Path::new("")),
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(""),
            ),
        }
    }

    /// The optional files of profile `name` beside this base. An exact base narrows them to
    /// one file with its own extension, so a profile is parsed in the base's format.
    pub(crate) fn profile(&self, pattern: &FilePattern, name: &str) -> Result<Self, InvalidName> {
        let (dir, base) = self.base();

        let Kind::Exact { path, .. } = &self.kind else {
            return Self::named(dir, base, pattern, name);
        };

        let mut file = dir.join(pattern.stem(base, name)?).into_os_string();

        if let Some(extension) = path.extension() {
            file.push(".");
            file.push(extension);
        }

        Ok(Self {
            kind: Kind::Exact {
                path: file.into(),
                presence: Presence::Optional,
            },
        })
    }

    /// Requests these files into `requests`, each layered as it is read: a search tries every
    /// extension of `S` in search order, and each file is parsed by the format of `S` that
    /// claims its extension.
    pub(crate) fn request<S: FormatSet>(&self, requests: &mut Requests) -> Result<(), ConfigError> {
        match &self.kind {
            Kind::Search { dir, base } => {
                for extension in S::extensions() {
                    let path = dir.join(format!("{base}.{extension}"));

                    requests.push(File::<S>::by_extension(path)?.optional());
                }
            }

            Kind::Exact { path, presence } => {
                if path.file_stem().and_then(|stem| stem.to_str()).is_none() {
                    return Err(ConfigError::UnsupportedFormat { path: path.clone() });
                }

                let file = File::<S>::by_extension(path)?;

                requests.push(match presence {
                    Presence::Required => file,
                    Presence::Optional => file.optional(),
                });
            }
        }

        Ok(())
    }
}

impl<S: FormatSet> Plan<S> for Files {
    fn round(
        &mut self,
        _round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        self.request::<S>(requests)?;

        Ok(Flow::Done)
    }
}

#[cfg(test)]
mod tests;
