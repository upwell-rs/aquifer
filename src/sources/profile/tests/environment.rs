//! An environment selector choosing the root's base name.

use std::borrow::Cow;

use tempfile::TempDir;

use super::{Fixed, execute, load, names, paths, pattern, plan, selection_error};
use crate::managed::SelectionError;
use crate::sources::engine::run;
use crate::sources::tests::{Lines, table, write};
use crate::sources::{Files, Phase, ProfilePlan, Select, Selector};
use crate::{ResolverChain, WatchHint};

#[test]
fn an_environment_replaces_the_roots_base_and_its_profiles_follow() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = application\n");
    let dev = write(dir.path(), "dev.lines", "a = dev\nb = dev\n");
    let eu = write(dir.path(), "dev-eu.lines", "a = eu\n");
    let resolvers = ResolverChain(vec![Box::new(Fixed("APP_ENV", "dev"))]);
    let plan = plan(dir.path(), Select::given(["eu"])).environment([
        Selector::Given(Vec::new()),
        Selector::Env(Cow::Borrowed("APP_ENV")),
    ]);

    let run = execute(plan, Phase::Load, &resolvers).expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "eu"), ("b", "dev")]));
    assert_eq!(paths(&run), [dev, eu], "the default root is not read");
}

#[test]
fn no_environment_name_keeps_the_roots_base() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = application\n");
    let plan =
        plan(dir.path(), Select::default()).environment([Selector::Env(Cow::Borrowed("APP_ENV"))]);

    let run = load(plan).expect("the run succeeds");

    assert_eq!(paths(&run), [base]);
}

#[test]
fn an_exact_root_keeps_its_extension_and_format() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = write(dir.path(), "application.conf", "a = application\n");
    let dev = write(dir.path(), "dev.conf", "a = dev\n");
    write(dir.path(), "dev.lines", "a = searched\n");
    let plan = ProfilePlan::new(Files::exact(root).format(Lines), pattern())
        .environment([Selector::Given(names(&["dev"]))]);

    let run = load(plan).expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "dev")]));
    assert_eq!(paths(&run), [dev]);
}

#[test]
fn an_environment_without_a_file_fails() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = application\n");
    let search =
        plan(dir.path(), Select::default()).environment([Selector::Given(names(&["prdo"]))]);
    let exact = ProfilePlan::new(
        Files::exact(dir.path().join("application.lines")),
        pattern(),
    )
    .environment([Selector::Given(names(&["prdo"]))]);

    let search = load(search)
        .err()
        .expect("a misspelt environment fails the load");
    let exact = load(exact)
        .err()
        .expect("a misspelt environment fails the load");

    assert_eq!(
        selection_error(&search),
        Some(("<given>", SelectionError::NoFile))
    );
    assert_eq!(
        selection_error(&exact),
        Some(("<given>", SelectionError::NoFile))
    );
}

#[test]
fn an_environment_must_be_one_valid_name_from_a_name_selector() {
    let dir = TempDir::new().expect("create a temp dir");
    let resolvers = ResolverChain(vec![Box::new(Fixed("APP_ENV", "dev, eu"))]);
    let several =
        plan(dir.path(), Select::default()).environment([Selector::Env(Cow::Borrowed("APP_ENV"))]);
    let base_key = plan(dir.path(), Select::default()).environment([
        Selector::Given(names(&["dev"])),
        Selector::BaseKey(Cow::Borrowed("env")),
    ]);
    let invalid =
        plan(dir.path(), Select::default()).environment([Selector::Given(names(&["../dev"]))]);

    let several = execute(several, Phase::Load, &resolvers)
        .err()
        .expect("two environments fail the load");
    let base_key = load(base_key)
        .err()
        .expect("a base key cannot select the environment");
    let invalid = load(invalid)
        .err()
        .expect("an invalid environment fails the load");

    assert_eq!(
        selection_error(&several),
        Some(("APP_ENV", SelectionError::MultipleEnvironments))
    );
    assert_eq!(
        selection_error(&base_key),
        Some(("env", SelectionError::BaseKeyForEnvironment))
    );
    assert_eq!(
        selection_error(&invalid),
        Some(("<given>", SelectionError::InvalidName { position: 0 }))
    );
}

#[test]
fn a_missing_environment_file_is_watched() {
    let dir = TempDir::new().expect("create a temp dir");
    let plan = plan(dir.path(), Select::default()).environment([Selector::Given(names(&["dev"]))]);

    let failed = run::<Lines, _>(plan, Phase::Load, &ResolverChain::empty(), None)
        .err()
        .expect("the environment has no file");

    assert_eq!(
        failed.watch,
        [WatchHint::File(dir.path().join("dev.lines"))],
        "creating the file triggers a reload"
    );
}
