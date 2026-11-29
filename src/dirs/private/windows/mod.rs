//! Private directory creation on Windows: a protected DACL granting the current user (and
//! `SYSTEM`) only. The Win32 calls live in [`sys`]; this module holds no unsafe code.

use std::io;
use std::os::windows::io::OwnedHandle;
use std::path::{Component, Path, PathBuf};

mod sys;

/// Keeps every checked path component open without delete sharing, so none can be renamed
/// or replaced while the [`EnsuredDir`](crate::dirs::EnsuredDir) holding it lives.
#[derive(Debug)]
pub(crate) struct Guard {
    _components: Vec<OwnedHandle>,
}

pub(crate) fn ensure_private_directory(path: &Path) -> io::Result<Guard> {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "private application directory must not contain '..'",
        ));
    }

    let private = sys::SecurityDescriptor::from_sddl(&private_sddl(&sys::current_user_sid()?))?;
    let mut current = PathBuf::new();
    let mut checked = Vec::new();
    let mut held = Vec::new();

    for component in path.components() {
        match component {
            // A drive/UNC prefix alone is syntax, not a directory (`C:` means a per-drive
            // working directory); its rooted form is opened on the following RootDir.
            Component::Prefix(_) => {
                current.push(component.as_os_str());

                continue;
            }
            Component::RootDir | Component::Normal(_) => current.push(component.as_os_str()),
            Component::CurDir => continue,
            Component::ParentDir => unreachable!("parent components are rejected above"),
        }

        let opened = match sys::open_component(&current) {
            Ok(opened) => opened,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                sys::create_directory(&current, &private)?;
                sys::open_component(&current)?
            }
            Err(error) => return Err(error),
        };

        check_component(&current, &opened)?;
        checked.push(current.clone());
        held.push(opened.handle);
    }

    verify_chain(&checked, &held)?;
    verify_private_acl(path, &private)?;

    Ok(Guard { _components: held })
}

/// The SDDL of a protected DACL granting full access to `user_sid` and `SYSTEM` only, owned
/// by `user_sid`.
fn private_sddl(user_sid: &str) -> String {
    format!("O:{user_sid}D:P(A;OICI;FA;;;{user_sid})(A;OICI;FA;;;SY)")
}

/// Rejects a component that is a reparse point or not a directory.
fn check_component(path: &Path, opened: &sys::OpenedComponent) -> io::Result<()> {
    if opened.is_reparse_point() {
        return Err(permission_denied(format!(
            "refusing reparse point in application directory: {}",
            path.display()
        )));
    }

    if !opened.is_directory() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!(
                "application directory path is not a directory: {}",
                path.display()
            ),
        ));
    }

    Ok(())
}

/// Fails unless every held component is still not a reparse point and its path still opens
/// the same file.
///
/// The walk opens each component by path, so an empty ancestor turned into a junction between
/// its check and the next open would redirect the rest of the walk. Once every component is
/// held, each ancestor contains the next one and NTFS refuses to make a non-empty directory a
/// reparse point, while the missing delete sharing stops renames; a chain that passes here
/// therefore stays pinned until the [`Guard`] drops.
fn verify_chain(paths: &[PathBuf], held: &[OwnedHandle]) -> io::Result<()> {
    for (path, handle) in paths.iter().zip(held) {
        let reopened = sys::open_component(path)?;

        if sys::is_reparse_point(handle)?
            || sys::identity(&reopened.handle)? != sys::identity(handle)?
        {
            return Err(permission_denied(format!(
                "application directory path changed while it was checked: {}",
                path.display()
            )));
        }
    }

    Ok(())
}

/// Fails unless the owner and DACL of `path` are exactly `expected`'s.
fn verify_private_acl(path: &Path, expected: &sys::SecurityDescriptor) -> io::Result<()> {
    let actual = sys::SecurityDescriptor::owner_and_dacl_of(path)?.owner_and_dacl_sddl()?;

    if actual != expected.owner_and_dacl_sddl()? {
        return Err(permission_denied(format!(
            "application directory owner or private ACL does not match the current user: {}",
            path.display()
        )));
    }

    Ok(())
}

fn permission_denied(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

/// Grants everyone full access to `path`, to test that `ensure` rejects it.
#[cfg(test)]
pub(crate) fn apply_world_access_for_test(path: &Path) -> io::Result<()> {
    sys::SecurityDescriptor::from_sddl("D:P(A;OICI;FA;;;WD)")?.apply_protected_dacl(path)
}

#[cfg(test)]
mod tests;
