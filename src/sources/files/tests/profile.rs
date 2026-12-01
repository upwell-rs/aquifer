//! A profile's files beside a base, as `ProfilePlan` names them.

use tempfile::TempDir;

use super::{Other, dashed, merged};
use crate::sources::Files;
use crate::sources::tests::{Lines, table, write};

#[test]
fn exact_root_narrows_profiles() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "app.lines", "a = root\n");
    let sibling = write(dir.path(), "app-dev.lines", "a = dev\n");
    write(dir.path(), "app-dev.other", "a = other\n");

    let profile = Files::exact(&root)
        .profile(&dashed(), "dev")
        .expect("a valid name");
    let absent = Files::exact(&root)
        .profile(&dashed(), "eu")
        .expect("a valid name");

    let (value, paths) = merged(profile);
    let (_, absent_paths) = merged(absent);

    assert_eq!(value, table(&[("a", "dev")]));
    assert_eq!(paths, [sibling], "only the root's extension is a candidate");
    assert!(
        absent_paths.is_empty(),
        "a narrowed profile file is optional"
    );
}

#[test]
fn a_search_root_profile_searches_every_extension() {
    let dir = TempDir::new().expect("create a temp dir");
    let lines = write(dir.path(), "application-dev.lines", "a = lines\n");
    let other = write(dir.path(), "application-dev.other", "a = other\n");

    let profile = Files::new(dir.path(), "application")
        .profile(&dashed(), "dev")
        .expect("a valid name");

    let (_, paths) = merged(profile);

    assert_eq!(paths, [lines, other]);
}

#[test]
fn formats_narrow_a_profile() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application-dev.lines", "a = dev lines\n");
    let other_dev = write(dir.path(), "application-dev.other", "a = dev other\n");

    let root = Files::new(dir.path(), "application").formats::<Other>();
    let profile = root.profile(&dashed(), "dev").expect("a valid name");

    let (_, profile_paths) = merged(profile);

    assert_eq!(profile_paths, [other_dev], "a profile keeps the narrowing");
}

#[test]
fn a_profile_takes_an_exact_files_format() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "app.conf", "a = root\n");
    let sibling = write(dir.path(), "app-dev.conf", "a = dev\n");

    let profile = Files::exact(&root)
        .format(Lines)
        .profile(&dashed(), "dev")
        .expect("a valid name");

    let (profile_value, profile_paths) = merged(profile);

    assert_eq!(profile_value, table(&[("a", "dev")]));
    assert_eq!(
        profile_paths,
        [sibling],
        "a profile is parsed in the root's format"
    );
}
