//! What fails a load with `ConfigError, ConfigErrorKind::Include`, and what its message holds.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{layers, load, names, plan};
use crate::managed::{ConfigError, ConfigErrorKind, IncludeError};
use crate::sources::tests::write;
use crate::sources::{FilePattern, Files, Origin, ProfilePlan, Select};

/// The including file and the reason of an include failure.
fn include_error(error: ConfigError) -> (PathBuf, IncludeError) {
    match error.into_kind() {
        ConfigErrorKind::Include {
            origin: Origin::File(path),
            reason,
        } => (path, reason),
        other => panic!("expected an include error, got {other:?}"),
    }
}

fn files(dir: &Path, names: &[&str]) -> Vec<Origin> {
    names
        .iter()
        .map(|name| Origin::File(dir.join(name)))
        .collect()
}

/// Root `dev`, whose includes name files directly: `shared` is `shared.<ext>`.
fn by_name(dir: &Path, profiles: &[&str]) -> ProfilePlan {
    let pattern = FilePattern::new("{name}").expect("the template is valid");

    ProfilePlan::new(Files::new(dir.to_path_buf(), "dev"), pattern)
        .profiles(Select::given(names(profiles)))
        .includes("include")
}

#[test]
fn a_cycle_between_includes_names_its_files() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [redis]\n");
    write(dir.path(), "dev.redis.lists", "include = [caching]\n");
    let caching = write(dir.path(), "dev.caching.lists", "include = [redis]\n");

    let error = load(plan(dir.path(), &[]))
        .err()
        .expect("a cycle fails the load");
    let message = error.to_string();

    assert_eq!(
        include_error(error),
        (
            caching,
            IncludeError::Cycle {
                chain: files(
                    dir.path(),
                    &["dev.redis.lists", "dev.caching.lists", "dev.redis.lists"]
                )
            }
        )
    );
    assert!(
        message.ends_with(
            "is part of an include cycle: dev.redis.lists → dev.caching.lists → dev.redis.lists"
        ),
        "{message}"
    );
}

#[test]
fn an_include_of_the_root_is_a_cycle() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [shared]\n");
    let shared = write(dir.path(), "shared.lists", "include = [dev]\n");
    let profiled = TempDir::new().expect("create a temp dir");
    write(profiled.path(), "dev.lists", "a = dev\n");
    let eu = write(profiled.path(), "eu.lists", "include = [dev]\n");

    let from_root = load(by_name(dir.path(), &[]))
        .err()
        .expect("the cycle fails");
    let from_profile = load(by_name(profiled.path(), &["eu"]))
        .err()
        .expect("a profile including the root fails");

    assert_eq!(
        include_error(from_root),
        (
            shared,
            IncludeError::Cycle {
                chain: files(dir.path(), &["dev.lists", "shared.lists", "dev.lists"])
            }
        )
    );
    assert_eq!(
        include_error(from_profile),
        (
            eu,
            IncludeError::Cycle {
                chain: files(profiled.path(), &["dev.lists", "eu.lists", "dev.lists"])
            }
        )
    );
}

#[test]
fn a_missing_include_lists_the_extensions_searched() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(
        dir.path(),
        "dev.lists",
        "include = [redis]\nsecret = hunter2\n",
    );

    let error = load(plan(dir.path(), &[]))
        .err()
        .expect("a missing include fails");
    let message = error.to_string();

    assert_eq!(
        include_error(error),
        (
            root.clone(),
            IncludeError::Missing {
                name: "redis".to_string(),
                searched: vec!["lists".to_string(), "more".to_string()],
            }
        )
    );
    assert_eq!(
        message,
        format!(
            "'{}' includes 'redis', which matches no file (searched: lists, more)",
            root.display()
        )
    );
}

#[test]
fn a_missing_profile_file_is_skipped_but_its_missing_include_fails() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "a = dev\n");
    let eu = write(dir.path(), "dev.eu.lists", "include = [nowhere]\n");

    let skipped = load(plan(dir.path(), &["absent"])).expect("an absent profile is skipped");
    let failed = load(plan(dir.path(), &["eu"]))
        .err()
        .expect("its include is required");

    assert_eq!(layers(&skipped), ["dev.lists"]);
    assert!(matches!(include_error(failed), (path, IncludeError::Missing { .. }) if path == eu));
}

/// A chain `dev → dev.n1 → … → dev.n{length}`.
fn chain(dir: &Path, length: usize) {
    write(dir, "dev.lists", "include = [n1]\n");

    for level in 1..=length {
        let next = if level < length {
            format!("include = [n{}]\n", level + 1)
        } else {
            "end = true\n".to_string()
        };

        write(dir, &format!("dev.n{level}.lists"), &next);
    }
}

#[test]
fn includes_nest_up_to_the_depth_and_no_further() {
    let dir = TempDir::new().expect("create a temp dir");
    chain(dir.path(), 8);
    let deep = TempDir::new().expect("create a temp dir");
    chain(deep.path(), 9);

    let eight = load(plan(dir.path(), &[])).expect("eight levels load");
    let nine = load(plan(deep.path(), &[]))
        .err()
        .expect("nine levels fail");
    let raised = load(plan(deep.path(), &[]).include_depth(9)).expect("a raised depth loads");

    assert_eq!(layers(&eight).len(), 9);
    assert_eq!(
        include_error(nine),
        (
            deep.path().join("dev.n8.lists"),
            IncludeError::TooDeep { limit: 8 }
        )
    );
    assert_eq!(layers(&raised).len(), 10);
}

#[test]
fn a_depth_above_the_maximum_is_clamped_so_a_chain_too_deep_fails_as_too_deep() {
    let at_most = TempDir::new().expect("create a temp dir");
    chain(at_most.path(), 32);
    let beyond = TempDir::new().expect("create a temp dir");
    chain(beyond.path(), 33);

    let thirty_two =
        load(plan(at_most.path(), &[]).include_depth(1000)).expect("thirty-two levels load");
    let thirty_three = load(plan(beyond.path(), &[]).include_depth(1000))
        .err()
        .expect("thirty-three levels fail");

    assert_eq!(layers(&thirty_two).len(), 33);
    assert_eq!(
        include_error(thirty_three),
        (
            beyond.path().join("dev.n32.lists"),
            IncludeError::TooDeep { limit: 32 }
        )
    );
}

/// A root including `count` files, all present.
fn wide(dir: &Path, count: usize) -> PathBuf {
    let listed: Vec<String> = (0..count).map(|index| format!("f{index}")).collect();

    for name in &listed {
        write(dir, &format!("dev.{name}.lists"), "x = 1\n");
    }

    write(
        dir,
        "dev.lists",
        &format!("include = [{}]\n", listed.join(", ")),
    )
}

#[test]
fn one_load_includes_at_most_256_files() {
    let dir = TempDir::new().expect("create a temp dir");
    wide(dir.path(), 256);
    let over = TempDir::new().expect("create a temp dir");
    let root = wide(over.path(), 257);

    let at_cap = load(plan(dir.path(), &[])).expect("256 includes load");
    let error = load(plan(over.path(), &[]))
        .err()
        .expect("257 includes fail");

    assert_eq!(layers(&at_cap).len(), 257);
    assert_eq!(
        include_error(error),
        (root, IncludeError::TooMany { limit: 256 })
    );
}

#[test]
fn an_include_key_of_another_shape_is_not_a_list() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "dev.lists", "include = true\n");
    let mixed = TempDir::new().expect("create a temp dir");
    let mixed_root = write(mixed.path(), "dev.lists", "include = [a, true]\n");

    let error = load(plan(dir.path(), &[])).err().expect("a boolean fails");
    let mixed_error = load(plan(mixed.path(), &[]))
        .err()
        .expect("a mixed list fails");

    assert_eq!(include_error(error), (root, IncludeError::NotAList));
    assert_eq!(
        include_error(mixed_error),
        (mixed_root, IncludeError::NotAList)
    );
}

#[test]
fn an_invalid_include_name_reports_its_position_not_the_name() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "dev.lists", "include = [ok, ../etc/passwd]\n");

    let error = load(plan(dir.path(), &[]))
        .err()
        .expect("an invalid name fails");
    let message = error.to_string();

    assert_eq!(
        include_error(error),
        (root, IncludeError::InvalidName { position: 1 })
    );
    assert!(!message.contains("passwd"), "{message}");
}

#[test]
fn the_dotted_pattern_never_reaches_the_root() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "dev.lists", "include = [dev]\n");
    write(dir.path(), "dev.dev.lists", "a = nested\n");

    let run = load(plan(dir.path(), &[])).expect("dev.dev is a file of its own");

    assert_eq!(layers(&run), ["dev.dev.lists", "dev.lists"]);
}
