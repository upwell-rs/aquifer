//! Replacing a config file atomically, once it is known to still hold what the edit read.
//!
//! The new text goes to a temporary file in the target's directory, so the rename never
//! crosses a file system, and the rename replaces the target: a reader sees the old file or the
//! new one, never half of one.

use std::fs::{self, Permissions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::sources::WriteTarget;
use crate::write::{WriteError, WriteErrorKind};

/// Numbers the temporary files of this process, so two writes never pick the same name.
static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// The text of the file at `path`, or `None` when it does not exist.
pub(super) fn read(path: &Path) -> Result<Option<String>, WriteError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(io_error(path, source)),
    }
}

/// Replaces the file of `target` with `text`, unless it no longer holds `read`, the text the
/// edit read (`None`: the file was absent), which is [`WriteErrorKind::Conflict`]. Returns
/// whether the file was created.
///
/// A symlink is resolved first and the file it points at is replaced, so the link stays. A new
/// file's missing parent directories are created. An existing file's permissions are copied
/// onto the new one; its owner is not.
pub(super) fn replace(
    target: &WriteTarget,
    read: Option<&str>,
    text: &str,
) -> Result<bool, WriteError> {
    let path = real_path(&target.path)?;
    let current = self::read(&path)?;

    if current.as_deref() != read {
        return Err(WriteErrorKind::Conflict {
            target: target.clone(),
        }
        .into());
    }

    write_atomically(&path, text).map_err(|source| io_error(&target.path, source))?;

    Ok(current.is_none())
}

/// The file a write replaces: `path` with its symlinks resolved, or `path` itself when it does
/// not exist yet.
fn real_path(path: &Path) -> Result<PathBuf, WriteError> {
    match fs::canonicalize(path) {
        Ok(real) => Ok(real),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(path.to_path_buf()),
        Err(source) => Err(io_error(path, source)),
    }
}

/// Writes `text` to a new temporary file beside `path`, with the permissions of the file at
/// `path`, and renames it over `path`. On failure the temporary file is removed and `path` is
/// untouched.
pub(super) fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    let directory = directory(path);
    let permissions = match fs::metadata(path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(directory)?;

            None
        }
        Err(error) => return Err(error),
    };
    let temporary = temporary_path(directory, path);
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = fill(file, permissions, text).and_then(|()| fs::rename(&temporary, path));

    if let Err(error) = written {
        // The write already failed with `error`; a temporary file that cannot be removed as
        // well changes nothing about that.
        let _ = fs::remove_file(&temporary);

        return Err(error);
    }

    sync_directory(directory);

    Ok(())
}

/// Gives `file` the `permissions` before any text is in it, then writes `text` and syncs it.
fn fill(mut file: fs::File, permissions: Option<Permissions>, text: &str) -> io::Result<()> {
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }

    file.write_all(text.as_bytes())?;

    file.sync_all()
}

/// The directory of `path`, `.` for a bare file name.
fn directory(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// `.<file name>.<pid>.<counter>.aquifer-tmp` in `directory`: hidden, unique within the
/// process, and never a file a plan reads, so a watcher's filter ignores it.
fn temporary_path(directory: &Path, path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(|| "config".into(), |name| name.to_string_lossy());
    let counter = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);

    directory.join(format!(
        ".{name}.{}.{counter}.aquifer-tmp",
        std::process::id()
    ))
}

/// Syncs `directory`, so the rename survives a crash. Best effort: the file is already
/// replaced, and a directory that cannot be opened or synced leaves the rename to the next
/// sync of the file system.
#[cfg(unix)]
fn sync_directory(directory: &Path) {
    if let Ok(directory) = fs::File::open(directory) {
        // Best effort, as above: the rename itself succeeded.
        let _ = directory.sync_all();
    }
}

/// Outside unix a directory cannot be opened to sync it, so the rename is left to the file
/// system.
#[cfg(not(unix))]
fn sync_directory(_directory: &Path) {}

fn io_error(path: &Path, source: io::Error) -> WriteError {
    WriteErrorKind::Io {
        path: path.to_path_buf(),
        source,
    }
    .into()
}

#[cfg(test)]
mod tests;
