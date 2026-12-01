//! Which file events are worth a reload, and which directories to watch for the hints.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use notify::EventKind;
use notify::event::{AccessKind, AccessMode, ModifyKind};

use crate::WatchHint;

/// The hinted files and directories, absolute and canonical, as events may name them, and the
/// directories on the way to them.
#[derive(Debug, Default)]
pub(super) struct Filter {
    files: HashSet<PathBuf>,
    /// Hinted directories: an event on any entry of one may change its listing.
    listed: HashSet<PathBuf>,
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
            match hint {
                WatchHint::File(path) => {
                    for form in forms(path) {
                        filter.on_the_way_to(form.ancestors().skip(1));
                        filter.files.insert(form);
                    }
                }

                WatchHint::Dir(path) => {
                    for form in forms(path) {
                        filter.on_the_way_to(form.ancestors());
                        filter.listed.insert(form);
                    }
                }
            }
        }

        filter
    }

    /// Records `dirs`, the directories on the way to a hint, as present or missing.
    fn on_the_way_to<'a>(&mut self, dirs: impl Iterator<Item = &'a Path>) {
        for dir in dirs {
            let set = if dir.exists() {
                &mut self.present
            } else {
                &mut self.missing
            };

            set.insert(dir.to_path_buf());
        }
    }

    /// Whether `event` touches a hinted file or an entry of a hinted directory, lies on the path
    /// to one that does not exist yet, or names no path at all (a rescan). Reads of a file are
    /// ignored.
    pub(super) fn matches(&self, event: &notify::Event) -> bool {
        if matches!(
            event.kind,
            EventKind::Access(kind) if kind != AccessKind::Close(AccessMode::Write)
        ) {
            return false;
        }

        event.paths.is_empty()
            || event.paths.iter().any(|path| {
                self.files.contains(path)
                    || path.parent().is_some_and(|dir| self.listed.contains(dir))
                    || self.on_the_way(event.kind, path)
            })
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

/// The directories to watch for `hints`: each file's directory and each hinted directory, or
/// the nearest ancestor that exists while one does not exist yet.
pub(super) fn watch_dirs(hints: &[WatchHint]) -> HashSet<PathBuf> {
    hints
        .iter()
        .map(|hint| match hint {
            WatchHint::File(path) => nearest_existing_dir(absolute(path).ancestors().skip(1)),
            WatchHint::Dir(path) => nearest_existing_dir(absolute(path).ancestors()),
        })
        .collect()
}

/// `path` as events may name it: absolute with its symlinks resolved, and absolute as given.
fn forms(path: &Path) -> [PathBuf; 2] {
    let path = absolute(path);

    [canonical(&path), path]
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn nearest_existing_dir<'a>(mut candidates: impl Iterator<Item = &'a Path>) -> PathBuf {
    candidates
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
