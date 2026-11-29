use tempfile::TempDir;

use crate::dirs::{DirKind, Directories};

fn temp_dir(tag: &str) -> TempDir {
    tempfile::Builder::new()
        .prefix(&format!("aquifer-dirs-{tag}-"))
        .tempdir()
        .expect("create temp directory")
}

#[cfg(unix)]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(path)
        .expect("read metadata")
        .permissions()
        .mode()
        & 0o777
}

#[cfg(unix)]
fn set_mode(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("set mode");
}

#[cfg(unix)]
#[test]
fn private_directories_are_created_with_restrictive_modes() {
    let fixture = temp_dir("mode");
    let root = fixture.path().join("app");

    let dirs = Directories::from_path(&root);

    let state = dirs.ensure(DirKind::State).expect("secure state directory");

    assert_eq!(mode(&root), 0o700, "the secure root");
    assert_eq!(mode(&state), 0o700, "the state directory");
    assert_eq!(state.path(), dirs.path(DirKind::State));
}

#[cfg(unix)]
#[test]
fn symlinked_application_root_is_rejected() {
    let fixture = temp_dir("symlink");
    let target = fixture.path().join("target");
    let link = fixture.path().join("link");
    std::fs::create_dir(&target).expect("create target");
    std::os::unix::fs::symlink(&target, &link).expect("create symlink");

    let dirs = Directories::from_path(&link);

    let error = dirs
        .ensure(DirKind::State)
        .expect_err("symlink must be rejected");

    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
}

#[cfg(unix)]
#[test]
fn group_writable_existing_root_is_rejected_before_permissions_change() {
    let fixture = temp_dir("group-writable-target");
    let root = fixture.path().join("app");
    std::fs::create_dir(&root).expect("create root");
    set_mode(&root, 0o770);

    let dirs = Directories::from_path(&root);

    let error = dirs
        .ensure(DirKind::State)
        .expect_err("unsafe target must be rejected");

    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(
        mode(&root),
        0o770,
        "validation must not silently chmod an unsafe pre-existing target"
    );
}

#[cfg(unix)]
#[test]
fn group_writable_ancestor_is_rejected() {
    let fixture = temp_dir("group-writable-ancestor");
    let ancestor = fixture.path().join("ancestor");
    std::fs::create_dir(&ancestor).expect("create ancestor");
    set_mode(&ancestor, 0o770);

    let dirs = Directories::from_path(ancestor.join("app"));

    let error = dirs
        .ensure(DirKind::State)
        .expect_err("unsafe ancestor must be rejected");

    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
}

#[cfg(unix)]
#[test]
fn ensuring_tmp_leaves_an_existing_tmp_unchanged_under_a_secure_root() {
    let fixture = temp_dir("tmp");
    let root = fixture.path().join("app");
    let tmp = root.join("tmp");
    std::fs::create_dir_all(&tmp).expect("create tmp");
    set_mode(&root, 0o700);
    set_mode(&tmp, 0o777);

    let dirs = Directories::from_path(&root);

    let ensured = dirs.ensure(DirKind::Tmp).expect("tmp is not private");

    assert_eq!(ensured.path(), tmp);
    assert_eq!(mode(&tmp), 0o777, "tmp keeps its mode");
    assert_eq!(mode(&root), 0o700, "the root stays private");
}

#[cfg(unix)]
#[test]
fn ensuring_tmp_first_creates_a_private_root() {
    let fixture = temp_dir("tmp-first");
    let root = fixture.path().join("app");

    let dirs = Directories::from_path(&root);

    dirs.ensure(DirKind::Tmp).expect("ensure tmp");

    assert_eq!(
        mode(&root),
        0o700,
        "the root is secured before tmp is created"
    );
    dirs.ensure(DirKind::State)
        .expect("a later private kind accepts the root");
}

#[test]
fn a_path_with_an_embedded_nul_is_rejected_before_touching_the_filesystem() {
    let fixture = temp_dir("nul");
    let root = fixture.path().join("app\0ignored");

    let dirs = Directories::from_path(&root);

    let error = dirs
        .ensure(DirKind::State)
        .expect_err("an embedded NUL must be rejected");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(
        !fixture.path().join("app").exists(),
        "the truncated path must not be created"
    );
}

#[test]
fn ensuring_tmp_creates_missing_parents() {
    let fixture = temp_dir("tmp-parents");
    let root = fixture.path().join("a").join("b");

    let dirs = Directories::from_path(&root);

    let ensured = dirs.ensure(DirKind::Tmp).expect("create tmp");

    assert!(ensured.is_dir());
}

#[cfg(windows)]
#[test]
fn private_directories_receive_and_retain_a_private_windows_acl() {
    let fixture = temp_dir("windows-private-acl");
    let root = fixture.path().join("app");
    let renamed = root.with_extension("renamed");

    let dirs = Directories::from_path(&root);

    let state = dirs
        .ensure(DirKind::State)
        .expect("secure Windows state directory");
    let again = dirs
        .ensure(DirKind::State)
        .expect("validate existing private ACL");

    assert!(root.is_dir());
    assert!(state.is_dir());
    assert!(
        std::fs::rename(&root, &renamed).is_err(),
        "ensured directory remains protected from ancestor replacement"
    );

    drop(state);
    drop(again);

    std::fs::rename(&root, &renamed).expect("protection releases with the EnsuredDir");
}

#[cfg(windows)]
#[test]
fn existing_directory_with_world_access_is_rejected() {
    let fixture = temp_dir("windows-world-access");
    let root = fixture.path().join("app");
    std::fs::create_dir(&root).expect("create root");
    super::apply_world_access_for_test(&root).expect("set unsafe ACL");

    let dirs = Directories::from_path(&root);

    let error = dirs
        .ensure(DirKind::State)
        .expect_err("unsafe ACL must be rejected");

    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
}

#[cfg(windows)]
#[test]
fn parent_segments_are_rejected_without_querying_an_incomplete_drive_prefix() {
    let relative = std::path::PathBuf::from("private")
        .join("..")
        .join("escape");

    let dirs = Directories::from_path(relative);

    let error = dirs
        .ensure(DirKind::State)
        .expect_err("parent traversal must be rejected");

    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}
