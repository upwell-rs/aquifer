//! Private directory creation on platforms other than unix and Windows.

use std::path::{Path, PathBuf};

/// Nothing to hold on platforms other than unix and Windows: the checks leave no handle open.
#[derive(Debug)]
pub(crate) struct Guard;

pub(crate) fn ensure_private_directory(path: &Path) -> std::io::Result<Guard> {
    let mut current = PathBuf::new();

    for component in path.components() {
        current.push(component);

        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "refusing symlinked application directory: {}",
                        current.display()
                    ),
                ));
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotADirectory,
                    format!(
                        "application directory path is not a directory: {}",
                        current.display()
                    ),
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&current)?;
            }
            Err(error) => return Err(error),
        }
    }

    Ok(Guard)
}
