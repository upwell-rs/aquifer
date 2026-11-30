use std::borrow::Cow;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{ProfilePlan, Select, Selector};
use crate::format::Formats;
use crate::managed::ConfigError;
use crate::sources::engine::{Run, RunError, run};
use crate::sources::tests::{Lines, table, write};
use crate::sources::{FilePattern, Files, Phase};
use crate::{ProviderError, Resolver, ResolverChain};

/// Answers one key with one value.
struct Fixed(&'static str, &'static str);

impl Resolver for Fixed {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Ok((key == self.0).then_some(Cow::Borrowed(self.1)))
    }
}

/// Fails every lookup.
struct Failing;

impl Resolver for Failing {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Err(ProviderError::unavailable())
    }
}

fn plan(dir: &Path, select: Select) -> ProfilePlan {
    let pattern = FilePattern::new("{base}-{name}").expect("the template is valid");

    ProfilePlan::new(Files::new(dir.to_path_buf(), "application"), pattern).profiles(select)
}

fn execute(
    plan: ProfilePlan,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<Run<ProfilePlan>, RunError> {
    run(plan, phase, &Formats::of::<(Lines,)>(), resolvers)
}

fn paths(run: &Run<ProfilePlan>) -> Vec<PathBuf> {
    run.origins
        .iter()
        .filter_map(|origin| origin.path())
        .map(Path::to_path_buf)
        .collect()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn given_is_verbatim_and_env_is_trimmed() {
    let dir = TempDir::new().expect("create a temp dir");
    let resolvers = ResolverChain(vec![Box::new(Fixed("P", " a, ,b ,"))]);

    let given = execute(
        plan(dir.path(), Select::given(["x", "y"])),
        Phase::Load,
        &resolvers,
    )
    .expect("the run succeeds");
    let env = execute(
        plan(dir.path(), Select::all([Selector::Env(Cow::Borrowed("P"))])),
        Phase::Load,
        &resolvers,
    )
    .expect("the run succeeds");

    assert_eq!(given.plan.selected(), names(&["x", "y"]));
    assert_eq!(env.plan.selected(), names(&["a", "b"]));
}

#[test]
fn all_puts_lower_priority_names_first() {
    let dir = TempDir::new().expect("create a temp dir");
    let resolvers = ResolverChain(vec![Box::new(Fixed("P", "a,b"))]);
    let select = Select::all([
        Selector::Given(names(&["cli"])),
        Selector::Env(Cow::Borrowed("P")),
    ]);

    let run = execute(plan(dir.path(), select), Phase::Load, &resolvers).expect("the run succeeds");

    assert_eq!(run.plan.selected(), names(&["a", "b", "cli"]));
}

#[test]
fn an_env_failure_is_a_provider_error() {
    let dir = TempDir::new().expect("create a temp dir");
    let resolvers = ResolverChain(vec![Box::new(Failing)]);
    let select = Select::all([Selector::Env(Cow::Borrowed("P"))]);

    let error = execute(plan(dir.path(), select), Phase::Load, &resolvers)
        .err()
        .expect("the lookup fails");

    assert!(
        matches!(&error, RunError::Config(ConfigError::Provider { key, .. }) if key == "P"),
        "{error:?}"
    );
}

#[test]
fn a_root_alone_is_one_round() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    write(dir.path(), "application-dev.lines", "a = dev\n");

    let run = execute(
        plan(dir.path(), Select::given(Vec::<String>::new())),
        Phase::Load,
        &ResolverChain::empty(),
    )
    .expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "base")]));
    assert_eq!(paths(&run), [base]);
}

#[test]
fn profiles_layer_in_selection_order_and_repeat() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    let dev = write(dir.path(), "application-dev.lines", "a = dev\n");
    let eu = write(dir.path(), "application-eu.lines", "a = eu\n");

    let run = execute(
        plan(dir.path(), Select::given(["dev", "eu", "dev"])),
        Phase::Load,
        &ResolverChain::empty(),
    )
    .expect("the run succeeds");

    assert_eq!(
        run.root,
        table(&[("a", "dev")]),
        "the repeated profile merges again last"
    );
    assert_eq!(paths(&run), [base, dev.clone(), eu, dev]);
}

#[test]
fn an_invalid_profile_name_is_skipped() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application-a b.lines", "a = invalid\n");
    let dev = write(dir.path(), "application-dev.lines", "a = dev\n");

    let run = execute(
        plan(dir.path(), Select::given(["a b", "dev"])),
        Phase::Load,
        &ResolverChain::empty(),
    )
    .expect("an invalid name does not fail the load");

    assert_eq!(run.root, table(&[("a", "dev")]));
    assert_eq!(
        paths(&run),
        [dev],
        "the file named after the invalid profile is not read"
    );
}

#[test]
fn a_reload_keeps_the_selection() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    let select = Select::all([Selector::Env(Cow::Borrowed("P"))]);
    let loading = ResolverChain(vec![Box::new(Fixed("P", "dev"))]);
    let failing = ResolverChain(vec![Box::new(Failing)]);

    let loaded =
        execute(plan(dir.path(), select), Phase::Load, &loading).expect("the load succeeds");
    let dev = write(dir.path(), "application-dev.lines", "a = dev\n");
    let reloaded =
        execute(loaded.plan, Phase::Reload, &failing).expect("a reload does not resolve again");

    assert_eq!(reloaded.plan.selected(), names(&["dev"]));
    assert_eq!(
        paths(&reloaded),
        [base, dev],
        "a profile file created after load is read"
    );
}
