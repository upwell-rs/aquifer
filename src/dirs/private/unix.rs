//! Private directory creation on unix.

use std::path::{Path, PathBuf};

/// Nothing to hold on unix: the checks leave no handle open.
#[derive(Debug)]
pub(crate) struct Guard;

pub(crate) fn ensure_private_directory(path: &Path) -> std::io::Result<Guard> {
    use std::fs::{DirBuilder, Permissions};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    const PRIVATE_MODE: u32 = 0o700;
    const UNSAFE_WRITE: u32 = 0o022;
    const STICKY: u32 = 0o1000;

    // SAFETY: `geteuid` takes no arguments, touches no memory and cannot fail.
    #[allow(unsafe_code)]
    let effective_uid = unsafe { libc::geteuid() };
    let mut current = PathBuf::new();

    for component in path.components() {
        current.push(component);

        let (metadata, created) = match std::fs::symlink_metadata(&current) {
            Ok(metadata) => (metadata, false),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match DirBuilder::new()
                    .recursive(false)
                    .mode(PRIVATE_MODE)
                    .create(&current)
                {
                    Ok(()) => (std::fs::symlink_metadata(&current)?, true),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        (std::fs::symlink_metadata(&current)?, false)
                    }
                    Err(error) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        };

        let target = current == path;

        if metadata.file_type().is_symlink() {
            // Root-owned platform aliases (for example macOS `/tmp`) are trusted
            // ancestors. The application directory itself is never allowed to be a
            // symlink, and neither are aliases planted by another local user.
            if target || metadata.uid() != 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "refusing symlinked application directory: {}",
                        current.display()
                    ),
                ));
            }
        }

        let followed = std::fs::metadata(&current)?;

        if !followed.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotADirectory,
                format!(
                    "application directory path is not a directory: {}",
                    current.display()
                ),
            ));
        }

        if target && followed.uid() != effective_uid {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "application directory is not owned by this user: {}",
                    current.display()
                ),
            ));
        }

        if target && !created && followed.mode() & UNSAFE_WRITE != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "application directory is writable by its group or other users: {}",
                    current.display()
                ),
            ));
        }

        if !target && followed.mode() & UNSAFE_WRITE != 0 && followed.mode() & STICKY == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "application directory has an unsafe writable ancestor: {}",
                    current.display()
                ),
            ));
        }
    }

    std::fs::set_permissions(path, Permissions::from_mode(PRIVATE_MODE))?;

    Ok(Guard)
}
