//! Write targets under a profile plan: a writable root is a target, or the root an
//! environment selects in its place, and no profile file or include ever is.

use std::path::Path;

use tempfile::TempDir;

use super::{load, pattern};
use crate::format::Format;
use crate::sources::tests::{Lines, write};
use crate::sources::write::Candidate;
use crate::sources::{Files, ProfilePlan, Select, Selector, WriteTarget};

fn candidate(path: &Path, present: bool) -> Candidate {
    Candidate {
        target: WriteTarget::new(path, Lines::ID),
        reader: Lines::ID,
        present,
    }
}

fn writable_root(dir: &Path) -> ProfilePlan {
    ProfilePlan::new(Files::new(dir, "application").writable(), pattern())
}

#[test]
fn the_root_is_a_target_and_its_profiles_are_not() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "application.lines", "a = application\n");
    write(dir.path(), "application-dev.lines", "a = dev\n");

    let run =
        load(writable_root(dir.path()).profiles(Select::given(["dev"]))).expect("the run succeeds");

    assert_eq!(run.writable, [candidate(&root, true)]);
}

#[test]
fn an_absent_root_is_a_target_where_it_would_merge() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = dir.path().join("application.lines");
    write(dir.path(), "application-dev.lines", "a = dev\n");

    let run =
        load(writable_root(dir.path()).profiles(Select::given(["dev"]))).expect("the run succeeds");

    assert_eq!(run.writable, [candidate(&root, false)]);
}

#[test]
fn an_absent_root_with_includes_is_still_a_target() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = dir.path().join("application.lines");
    write(dir.path(), "application-dev.lines", "include = shared\n");
    write(dir.path(), "application-shared.lines", "a = shared\n");

    let run = load(
        writable_root(dir.path())
            .profiles(Select::given(["dev"]))
            .includes("include"),
    )
    .expect("the run succeeds");

    assert_eq!(
        run.writable,
        [candidate(&root, false)],
        "neither the profile nor its include is a target"
    );
}

#[test]
fn the_root_an_environment_selects_is_the_target() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = application\n");
    let prod = write(dir.path(), "prod.lines", "a = prod\n");
    write(dir.path(), "prod-eu.lines", "a = eu\n");

    let run = load(
        writable_root(dir.path())
            .environment([Selector::Given(vec!["prod".into()])])
            .profiles(Select::given(["eu"])),
    )
    .expect("the run succeeds");

    assert_eq!(run.writable, [candidate(&prod, true)]);
}

#[test]
fn an_unmarked_root_is_no_target() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = application\n");

    let run = load(ProfilePlan::new(
        Files::new(dir.path(), "application"),
        pattern(),
    ))
    .expect("the run succeeds");

    assert!(run.writable.is_empty());
}
