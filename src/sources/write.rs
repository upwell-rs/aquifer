//! The files an application may write changed settings back to (aquifer#65): the public
//! [`WriteTarget`], and the run's record of them that the reloader keeps.

use std::path::PathBuf;

use super::source::Source;
use crate::ConfigValue;
use crate::format::FormatId;

/// A file an application may write settings back to, and the format it is written with.
/// Its source may read it with a more lenient one, such as `Json5` for a `.json` file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct WriteTarget {
    /// The file, as the plan names it.
    pub path: PathBuf,
    /// The format it is written with.
    pub format: FormatId,
}

impl WriteTarget {
    /// The file at `path`, written with the format `format`.
    pub fn new(path: impl Into<PathBuf>, format: FormatId) -> Self {
        Self {
            path: path.into(),
            format,
        }
    }
}

/// A write target that a run layered, the format its source reads it with, and whether its file
/// was present. An absent optional file is recorded where it would have merged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) target: WriteTarget,
    /// The format the source reads the file with, which may differ from the target's, the one
    /// that writes it.
    pub(crate) reader: FormatId,
    pub(crate) present: bool,
}

impl Candidate {
    /// The write target of `source`, which read `value` (`None` when its file was absent), or
    /// `None` when it has no target.
    pub(crate) fn of(source: &dyn Source, value: Option<&ConfigValue>) -> Option<Self> {
        let target = source.write_target()?;

        Some(Self {
            reader: source.read_format().unwrap_or(target.format),
            target,
            present: value.is_some(),
        })
    }
}

/// Where an edit without a path writes: the present candidate with the highest precedence,
/// else the first candidate in merge order.
pub(crate) fn default_candidate(candidates: &[Candidate]) -> Option<&Candidate> {
    candidates
        .iter()
        .rev()
        .find(|candidate| candidate.present)
        .or_else(|| candidates.first())
}

/// Every target of `candidates` once, in merge order of its first layer.
pub(crate) fn targets(candidates: &[Candidate]) -> Vec<WriteTarget> {
    let mut targets: Vec<WriteTarget> = Vec::with_capacity(candidates.len());

    for candidate in candidates {
        if !targets.contains(&candidate.target) {
            targets.push(candidate.target.clone());
        }
    }

    targets
}

/// A staged read: while a plan runs, the source whose write target is the file at `path`
/// reads `value` instead of the disk, present whether or not the file exists. An edit is
/// staged through it, so it is validated before it is written.
pub(crate) struct ReadOverride {
    path: PathBuf,
    value: ConfigValue,
}

impl ReadOverride {
    /// The file at `path`, as the plan names it, reading `value`.
    pub(crate) fn new(path: impl Into<PathBuf>, value: ConfigValue) -> Self {
        Self {
            path: path.into(),
            value,
        }
    }

    /// What `source` reads instead of the disk: this override's value when its write target
    /// is this override's file, else `None`.
    pub(crate) fn value_for(&self, source: &dyn Source) -> Option<ConfigValue> {
        source
            .write_target()
            .filter(|target| target.path == self.path)
            .map(|_| self.value.clone())
    }
}
