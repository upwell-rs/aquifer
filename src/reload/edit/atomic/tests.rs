//! The atomic write: the content check, the rename, and what a failure leaves behind.

use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::format::FormatId;

fn target(path: &Path) -> WriteTarget {
    WriteTarget::new(path, FormatId::new("test"))
}

/// The temporary files left in `dir`.
fn temporaries(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .expect("list the directory")
        .map(|entry| entry.expect("a directory entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".aquifer-tmp"))
        .collect()
}

#[test]
fn replace_writes_the_text_over_the_file_it_read() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("config.toml");
    fs::write(&path, "a = 1\n").expect("write the file");

    let created = replace(&target(&path), Some("a = 1\n"), "a = 2\n").expect("the write succeeds");

    assert!(!created);
    assert_eq!(fs::read_to_string(&path).expect("read the file"), "a = 2\n");
    assert!(temporaries(dir.path()).is_empty());
}

#[test]
fn replace_creates_an_absent_file_and_its_missing_directories() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("app").join("nested").join("config.toml");

    let created = replace(&target(&path), None, "a = 1\n").expect("the write succeeds");

    assert!(created);
    assert_eq!(fs::read_to_string(&path).expect("read the file"), "a = 1\n");
}

#[test]
fn replace_refuses_a_file_that_changed_since_it_was_read() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("config.toml");
    let created_meanwhile = dir.path().join("new.toml");
    fs::write(&path, "a = 3\n").expect("write the file");
    fs::write(&created_meanwhile, "b = 1\n").expect("write the file");

    let changed = replace(&target(&path), Some("a = 1\n"), "a = 2\n");
    let created = replace(&target(&created_meanwhile), None, "b = 2\n");

    for (result, path, kept) in [
        (changed, &path, "a = 3\n"),
        (created, &created_meanwhile, "b = 1\n"),
    ] {
        let error = result.expect_err("the file changed on disk");

        assert!(
            matches!(error.kind(), WriteErrorKind::Conflict { target } if target.path == *path),
            "{error:?}"
        );
        assert_eq!(fs::read_to_string(path).expect("read the file"), kept);
    }

    assert!(temporaries(dir.path()).is_empty());
}

#[test]
fn a_failed_write_leaves_no_temporary_file_and_the_target_untouched() {
    let dir = TempDir::new().expect("create a temp dir");
    let occupied = dir.path().join("config.toml");
    fs::create_dir(&occupied).expect("create a directory where the file goes");
    fs::write(occupied.join("inside"), "kept").expect("fill the directory");

    let failed = write_atomically(&occupied, "a = 1\n");

    assert!(
        failed.is_err(),
        "a file cannot replace a non-empty directory"
    );
    assert!(temporaries(dir.path()).is_empty());
    assert_eq!(
        fs::read_to_string(occupied.join("inside")).expect("read the kept file"),
        "kept"
    );
}

#[cfg(unix)]
#[test]
fn replace_keeps_the_file_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("config.toml");
    fs::write(&path, "a = 1\n").expect("write the file");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("restrict the file");

    replace(&target(&path), Some("a = 1\n"), "a = 2\n").expect("the write succeeds");

    let mode = fs::metadata(&path)
        .expect("stat the file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn replace_writes_through_a_symlink_and_keeps_it() {
    let dir = TempDir::new().expect("create a temp dir");
    let real = dir.path().join("dotfiles").join("config.toml");
    let link = dir.path().join("config.toml");
    fs::create_dir(real.parent().expect("a parent")).expect("create the dotfiles dir");
    fs::write(&real, "a = 1\n").expect("write the file");
    std::os::unix::fs::symlink(&real, &link).expect("link the file");

    replace(&target(&link), Some("a = 1\n"), "a = 2\n").expect("the write succeeds");

    assert!(
        fs::symlink_metadata(&link)
            .expect("stat the link")
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).expect("read the file"), "a = 2\n");
}

#[test]
fn read_is_none_for_an_absent_file() {
    let dir = TempDir::new().expect("create a temp dir");

    assert_eq!(
        read(&dir.path().join("absent.toml")).expect("an absent file reads"),
        None
    );
}
