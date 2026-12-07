//! The edits a [`FileEdit`](crate::write::FileEdit) records, replayed onto a format's document.

use std::fmt;
use std::path::PathBuf;

use super::{Document, Edit};
use crate::ConfigValue;
use crate::format::FormatId;
use crate::write::{WriteError, WriteErrorKind};

/// [`EditSet::edit`](super::EditSet::edit) of one set, as a plain function: how the edit
/// recorder reaches the format of the set that edits its file, without naming the set.
pub(crate) type EditFn = fn(FormatId, &str, &Edits) -> Option<Result<String, WriteError>>;

/// The checked edits to one config file, in the order they were recorded. Its `Debug` lists the
/// edited paths, never a value.
pub struct Edits {
    file: PathBuf,
    ops: Vec<Op>,
}

/// One recorded edit at a dotted path.
enum Op {
    Set { path: String, value: ConfigValue },
    Remove { path: String },
}

impl Edits {
    /// No edits yet to `file`, the path a parse failure names.
    pub(crate) fn new(file: impl Into<PathBuf>) -> Self {
        Self {
            file: file.into(),
            ops: Vec::new(),
        }
    }

    /// Records setting the dotted `path` to `value`.
    pub(crate) fn set(&mut self, path: &str, value: ConfigValue) {
        self.ops.push(Op::Set {
            path: path.to_string(),
            value,
        });
    }

    /// Records removing the dotted `path`.
    pub(crate) fn remove(&mut self, path: &str) {
        self.ops.push(Op::Remove {
            path: path.to_string(),
        });
    }

    /// The dotted paths of the recorded `set`s, in order.
    pub(crate) fn set_paths(&self) -> impl Iterator<Item = &str> {
        self.ops.iter().filter_map(|op| match op {
            Op::Set { path, .. } => Some(path.as_str()),
            Op::Remove { .. } => None,
        })
    }

    /// Drops the last recorded edit, after it failed a check.
    pub(crate) fn undo(&mut self) {
        self.ops.pop();
    }

    /// Opens `text` as a document of `H`, replays the edits onto it and returns the edited text.
    pub(crate) fn apply<H: Edit>(&self, text: &str) -> Result<String, WriteError> {
        let mut document = H::open(text).map_err(|source| WriteErrorKind::Parse {
            path: self.file.clone(),
            source,
        })?;

        for op in &self.ops {
            op.replay(&mut document)?;
        }

        document.finish()
    }
}

impl Op {
    fn path(&self) -> &str {
        match self {
            Self::Set { path, .. } | Self::Remove { path } => path,
        }
    }

    fn replay(&self, document: &mut impl Document) -> Result<(), WriteError> {
        let segments: Vec<&str> = self.path().split('.').collect();

        match self {
            Self::Set { value, .. } => document.set(&segments, value),
            Self::Remove { .. } => document.remove(&segments).map(drop),
        }
    }
}

impl fmt::Debug for Edits {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Edits")
            .field("file", &self.file)
            .field("paths", &self.ops.iter().map(Op::path).collect::<Vec<_>>())
            .finish()
    }
}
