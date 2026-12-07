mod base_key;
mod environment;
mod includes;
mod reload;
#[cfg(feature = "write")]
mod write;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::{ProfilePlan, Select, Selector};
use crate::managed::{ConfigError, ConfigErrorKind, SelectionError};
use crate::sources::engine::{Run, run};
use crate::sources::tests::{Lines, table, write};
use crate::sources::{FilePattern, Files, Narrowing, Origin, Phase};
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
        Err(ProviderError::timeout())
    }
}

fn pattern() -> FilePattern {
    FilePattern::new("{base}-{name}").expect("the template is valid")
}

fn plan(dir: &Path, select: Select) -> ProfilePlan {
    ProfilePlan::new(Files::new(dir.to_path_buf(), "application"), pattern()).profiles(select)
}

fn execute<N: Narrowing>(
    plan: ProfilePlan<N>,
    phase: Phase,
    resolvers: &ResolverChain,
) -> Result<Run<ProfilePlan<N>>, ConfigError> {
    run::<Lines, _>(plan, phase, resolvers, None).map_err(ConfigError::from)
}

fn load<N: Narrowing>(plan: ProfilePlan<N>) -> Result<Run<ProfilePlan<N>>, ConfigError> {
    execute(plan, Phase::Load, &ResolverChain::empty())
}

fn paths<N>(run: &Run<ProfilePlan<N>>) -> Vec<PathBuf> {
    run.origins
        .iter()
        .filter_map(Origin::path)
        .map(Path::to_path_buf)
        .collect()
}

/// The profile names a run selected.
fn selected(run: &Run<ProfilePlan>) -> Vec<String> {
    run.plan
        .chosen
        .profiles
        .iter()
        .flatten()
        .map(|profile| profile.name.clone())
        .collect()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

/// The selection error a failed run reports, with its key.
fn selection_error(error: &ConfigError) -> Option<(&str, SelectionError)> {
    match error.kind() {
        ConfigErrorKind::InvalidSelection { key, reason } => Some((key, *reason)),
        _ => None,
    }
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

    assert_eq!(selected(&given), names(&["x", "y"]));
    assert_eq!(selected(&env), names(&["a", "b"]));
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

    assert_eq!(selected(&run), names(&["a", "b", "cli"]));
}

#[test]
fn first_takes_the_first_selector_that_yields_a_name() {
    let dir = TempDir::new().expect("create a temp dir");
    let resolvers = ResolverChain(vec![Box::new(Fixed("P", "a,b"))]);
    let skipped = Select::first([
        Selector::Given(Vec::new()),
        Selector::Env(Cow::Borrowed("P")),
    ]);
    let winning = Select::first([
        Selector::Given(names(&["cli"])),
        Selector::Env(Cow::Borrowed("P")),
    ]);

    let fallback =
        execute(plan(dir.path(), skipped), Phase::Load, &resolvers).expect("the run succeeds");
    let first =
        execute(plan(dir.path(), winning), Phase::Load, &resolvers).expect("the run succeeds");

    assert_eq!(
        selected(&fallback),
        names(&["a", "b"]),
        "an empty selector yields to the next"
    );
    assert_eq!(
        selected(&first),
        names(&["cli"]),
        "the first selector with a name wins alone"
    );
}

#[test]
fn given_ignores_the_resolver_chain() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = base\n");
    write(dir.path(), "application-cli.lines", "a = cli\n");
    write(dir.path(), "application-ambient.lines", "a = ambient\n");
    let resolvers = ResolverChain(vec![Box::new(Fixed("UPWELL_PROFILES", "ambient"))]);

    let run = execute(
        plan(dir.path(), Select::given(["cli"])),
        Phase::Load,
        &resolvers,
    )
    .expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "cli")]));
    assert_eq!(run.origins.len(), 2);
}

#[test]
fn an_env_selector_reads_only_the_managers_chain() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    write(dir.path(), "application-ambient.lines", "a = ambient\n");
    let select = Select::all([Selector::Env(Cow::Borrowed("UPWELL_PROFILES"))]);
    let ambient = ResolverChain(vec![Box::new(Fixed("UPWELL_PROFILES", "ambient"))]);

    let control =
        execute(plan(dir.path(), select.clone()), Phase::Load, &ambient).expect("the run succeeds");
    let isolated = execute(
        plan(dir.path(), select),
        Phase::Load,
        &ResolverChain::empty(),
    )
    .expect("the run succeeds");

    assert_eq!(control.root, table(&[("a", "ambient")]));

    assert_eq!(isolated.root, table(&[("a", "base")]));
    assert_eq!(paths(&isolated), [base]);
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
        matches!(error.kind(), ConfigErrorKind::Provider { key, source: ProviderError::Timeout { .. } } if key == "P"),
        "{error:?}"
    );
}

#[test]
fn a_root_alone_is_one_round() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    write(dir.path(), "application-dev.lines", "a = dev\n");

    let run =
        load(plan(dir.path(), Select::given(Vec::<String>::new()))).expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "base")]));
    assert_eq!(paths(&run), [base]);
}

#[test]
fn profiles_layer_in_selection_order_and_repeat() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    let dev = write(dir.path(), "application-dev.lines", "a = dev\n");
    let eu = write(dir.path(), "application-eu.lines", "a = eu\n");

    let run =
        load(plan(dir.path(), Select::given(["dev", "eu", "dev"]))).expect("the run succeeds");

    assert_eq!(
        run.root,
        table(&[("a", "dev")]),
        "the repeated profile merges again last"
    );
    assert_eq!(paths(&run), [base, dev.clone(), eu, dev]);
}

#[test]
fn an_exact_root_reads_its_profile_siblings_in_order() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "custom.lines", "a = base\nb = base\n");
    let first = write(dir.path(), "custom-first.lines", "a = first\n");
    let second = write(dir.path(), "custom-second.lines", "a = second\n");
    let root = Files::exact(&base);

    let run = load(
        ProfilePlan::new(root, pattern()).profiles(Select::given(["first", "missing", "second"])),
    )
    .expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "second"), ("b", "base")]));
    assert_eq!(
        paths(&run),
        [base, first, second],
        "a profile with no file is skipped"
    );
}

#[test]
fn an_invalid_profile_name_fails_with_its_selector_and_position() {
    let dir = TempDir::new().expect("create a temp dir");
    let resolvers = ResolverChain(vec![Box::new(Fixed("P", "dev,,../secret"))]);
    let given = plan(dir.path(), Select::given(["dev", "a b"]));
    let env = plan(dir.path(), Select::all([Selector::Env(Cow::Borrowed("P"))]));

    let given = execute(given, Phase::Load, &resolvers)
        .err()
        .expect("an invalid name fails the load");
    let env = execute(env, Phase::Load, &resolvers)
        .err()
        .expect("an invalid name fails the load");

    assert_eq!(
        selection_error(&given),
        Some(("<given>", SelectionError::InvalidName { position: 1 }))
    );
    assert_eq!(
        given.to_string(),
        "invalid selection from '<given>': entry 1 is not a valid name"
    );

    assert_eq!(
        selection_error(&env),
        Some(("P", SelectionError::InvalidName { position: 2 })),
        "an empty entry still counts"
    );
    assert!(
        !env.to_string().contains("secret"),
        "the message never shows the name: {env}"
    );
}

#[test]
fn an_invalid_profile_name_reads_no_profile() {
    let dir = TempDir::new().expect("create a temp dir");
    write(
        dir.path(),
        "application-dev.lines",
        "not a line of the format\n",
    );

    let error = load(plan(dir.path(), Select::given(["dev", "a b"])))
        .err()
        .expect("an invalid name fails the load");

    assert!(
        selection_error(&error).is_some(),
        "a profile read first would be a parse error: {error:?}"
    );
}

#[test]
fn a_profile_naming_the_root_file_is_rejected() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = base\n");
    let pattern = FilePattern::new("{name}").expect("the template is valid");
    let root = Files::new(dir.path().to_path_buf(), "application");

    let error =
        load(ProfilePlan::new(root, pattern).profiles(Select::given(["dev", "application"])))
            .err()
            .expect("the root is not a profile");

    assert_eq!(
        selection_error(&error),
        Some(("<given>", SelectionError::RootFile { position: 1 }))
    );
}
