//! Private directory creation on unix. The libc calls live in [`sys`]; the checks are pure
//! functions over each component's owner and mode.

use std::fs::{DirBuilder, Metadata, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

mod sys;

const PRIVATE_MODE: u32 = 0o700;
const UNSAFE_WRITE: u32 = 0o022;
const STICKY: u32 = 0o1000;
const ROOT: u32 = 0;

/// Nothing to hold on unix: the checks leave no handle open.
#[derive(Debug)]
pub(crate) struct Guard;

/// The owner and mode bits of one path component, as the checks read them.
#[derive(Clone, Copy, Debug)]
struct Entry {
    uid: u32,
    mode: u32,
}

impl Entry {
    fn of(metadata: &Metadata) -> Self {
        Self {
            uid: metadata.uid(),
            mode: metadata.mode(),
        }
    }
}

pub(crate) fn ensure_private_directory(path: &Path) -> io::Result<Guard> {
    let effective_uid = sys::effective_uid();
    let components = prefixes(path)?;
    let Some(target) = components.last().cloned() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "private application directory path is empty",
        ));
    };

    for current in &components {
        let is_target = *current == target;
        let (metadata, created) = open_or_create(current)?;

        if metadata.file_type().is_symlink() && (is_target || metadata.uid() != ROOT) {
            // Root-owned platform aliases (for example macOS `/tmp`) are trusted ancestors.
            // The application directory itself is never a symlink, and neither are aliases
            // planted by another local user.
            return Err(denied("refusing symlinked application directory", current));
        }

        let followed = std::fs::metadata(current)?;

        if !followed.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                format!(
                    "application directory path is not a directory: {}",
                    current.display()
                ),
            ));
        }

        let entry = Entry::of(&followed);
        let verdict = if is_target {
            check_target(entry, created, effective_uid)
        } else {
            check_ancestor(entry, effective_uid)
        };

        verdict.map_err(|reason| denied(reason, current))?;
    }

    std::fs::set_permissions(&target, Permissions::from_mode(PRIVATE_MODE))?;

    Ok(Guard)
}

/// Every prefix of `path`, made absolute, from the filesystem root to `path` itself: the
/// order they are checked and created in. A relative path is resolved against the working
/// directory, so the working directory and its parents are checked too.
///
/// [`std::path::absolute`] neither follows symlinks nor touches the filesystem, so every
/// symlink on the way stays visible to the checks.
fn prefixes(path: &Path) -> io::Result<Vec<PathBuf>> {
    let absolute = std::path::absolute(path)?;
    let mut current = PathBuf::new();

    Ok(absolute
        .components()
        .map(|component| {
            current.push(component);

            current.clone()
        })
        .collect())
}

/// The metadata of `path` without following a final symlink, creating it as a private
/// directory first when it is missing; the flag says whether this call created it.
fn open_or_create(path: &Path) -> io::Result<(Metadata, bool)> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => Ok((metadata, false)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match DirBuilder::new()
                .recursive(false)
                .mode(PRIVATE_MODE)
                .create(path)
            {
                Ok(()) => Ok((std::fs::symlink_metadata(path)?, true)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    Ok((std::fs::symlink_metadata(path)?, false))
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

/// Rejects an application directory another user owns, or an existing one its group or other
/// users may write to (it is left unchanged rather than chmod-ed).
fn check_target(entry: Entry, created: bool, effective_uid: u32) -> Result<(), &'static str> {
    if entry.uid != effective_uid {
        return Err("application directory is not owned by this user");
    }

    if !created && entry.mode & UNSAFE_WRITE != 0 {
        return Err("application directory is writable by its group or other users");
    }

    Ok(())
}

/// Rejects an ancestor through which another user could rename or replace what follows it:
/// one owned by anyone but root or this user (a directory's owner may rename its entries even
/// when it is sticky), or one others may write to without the sticky bit.
fn check_ancestor(entry: Entry, effective_uid: u32) -> Result<(), &'static str> {
    if entry.uid != ROOT && entry.uid != effective_uid {
        return Err("application directory has an ancestor owned by another user");
    }

    if entry.mode & UNSAFE_WRITE != 0 && entry.mode & STICKY == 0 {
        return Err("application directory has an unsafe writable ancestor");
    }

    Ok(())
}

fn denied(reason: &str, path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{reason}: {}", path.display()),
    )
}

#[cfg(test)]
mod tests;
