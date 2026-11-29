use std::process::Command;

use tempfile::TempDir;

use super::*;

fn held(path: &Path) -> OwnedHandle {
    sys::open_component(path).expect("open component").handle
}

#[test]
fn an_unchanged_chain_is_accepted() {
    let root = TempDir::new().expect("create root");
    let dir = root.path().join("app");
    std::fs::create_dir(&dir).expect("create directory");

    let handles = [held(root.path()), held(&dir)];

    verify_chain(&[root.path().to_path_buf(), dir], &handles).expect("chain is unchanged");
}

#[test]
fn a_chain_whose_path_now_opens_another_directory_is_rejected() {
    let root = TempDir::new().expect("create root");
    let opened = root.path().join("opened");
    let other = root.path().join("other");
    std::fs::create_dir(&opened).expect("create opened directory");
    std::fs::create_dir(&other).expect("create other directory");

    let handles = [held(&opened)];

    let error = verify_chain(&[other], &handles).expect_err("a different file must be rejected");

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn a_held_component_that_is_a_junction_is_rejected() {
    let root = TempDir::new().expect("create root");
    let target = root.path().join("target");
    let junction = root.path().join("junction");
    std::fs::create_dir(&target).expect("create junction target");
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&target)
        .status()
        .expect("run mklink");
    assert!(status.success(), "mklink /J failed: {status}");

    let handles = [held(&junction)];

    let error = verify_chain(&[junction], &handles).expect_err("a junction must be rejected");

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}
