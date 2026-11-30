//! Which file events are worth a reload, and which directories to watch for the hints.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use notify::EventKind;
use notify::event::{AccessKind, AccessMode, ModifyKind};

use crate::WatchHint;

/// The hinted files, absolute and canonical, as events may name them, and the directories on the
/// way to them.
#[derive(Debug, Default)]
pub(super) struct Filter {
    files: HashSet<PathBuf>,
    /// Directories that do not exist yet: any event on one may be the directory appearing.
    missing: HashSet<PathBuf>,
    /// Directories that exist: only their removal or renaming matters, since backends such as
    /// FSEvents also report the directory itself when a neighbour of the file changes.
    present: HashSet<PathBuf>,
}

impl Filter {
    pub(super) fn new(hints: &[WatchHint]) -> Self {
        let mut filter = Self::default();

        for hint in hints {
            let WatchHint::File(path) = hint;
            let path = absolute(path);

            for form in [canonical(&path), path] {
                for ancestor in form.ancestors().skip(1) {
                    let dirs = if ancestor.exists() {
                        &mut filter.present
                    } else {
                        &mut filter.missing
                    };

                    dirs.insert(ancestor.to_path_buf());
                }

                filter.files.insert(form);
            }
        }

        filter
    }

    /// Whether `event` touches a hinted file, lies on the path to one that does not exist yet,
    /// or names no path at all (a rescan). Reads of a file are ignored.
    pub(super) fn matches(&self, event: &notify::Event) -> bool {
        if matches!(
            event.kind,
            EventKind::Access(kind) if kind != AccessKind::Close(AccessMode::Write)
        ) {
            return false;
        }

        event.paths.is_empty()
            || event
                .paths
                .iter()
                .any(|path| self.files.contains(path) || self.on_the_way(event.kind, path))
    }

    /// Whether `event` names a directory on the path to a hinted file (not the file itself):
    /// one that may be about to appear, or one that vanished or moved.
    pub(super) fn hits_ancestor(&self, event: &notify::Event) -> bool {
        event
            .paths
            .iter()
            .any(|path| !self.files.contains(path) && self.on_the_way(event.kind, path))
    }

    fn on_the_way(&self, kind: EventKind, path: &Path) -> bool {
        self.missing.contains(path) || (self.present.contains(path) && removes_or_moves(kind))
    }
}

fn removes_or_moves(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    )
}

/// The directories to watch for `hints`: each file's directory, or the nearest ancestor that
/// exists when that directory does not exist yet.
pub(super) fn watch_dirs(hints: &[WatchHint]) -> HashSet<PathBuf> {
    hints
        .iter()
        .map(|hint| {
            let WatchHint::File(path) = hint;

            nearest_existing_dir(&absolute(path))
        })
        .collect()
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn nearest_existing_dir(file: &Path) -> PathBuf {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.is_dir())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// `path` with its nearest existing ancestor canonicalized (symlinks resolved), so events that
/// name the real location still match.
fn canonical(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        let Ok(real) = ancestor.canonicalize() else {
            continue;
        };

        return match path.strip_prefix(ancestor) {
            Ok(rest) => real.join(rest),
            Err(_) => path.to_path_buf(),
        };
    }

    path.to_path_buf()
}

#[cfg(test)]
mod tests;
