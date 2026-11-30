//! What a reload keeps of the load's selection.

use std::borrow::Cow;

use tempfile::TempDir;

use super::{Failing, Fixed, execute, names, paths, plan, selected};
use crate::ResolverChain;
use crate::sources::tests::{table, write};
use crate::sources::{Phase, Select, Selector};

fn by_env() -> Select {
    Select::all([Selector::Env(Cow::Borrowed("P"))])
}

#[test]
fn a_reload_keeps_the_selection() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "application.lines", "a = base\n");
    let loading = ResolverChain(vec![Box::new(Fixed("P", "dev"))]);
    let failing = ResolverChain(vec![Box::new(Failing)]);

    let loaded =
        execute(plan(dir.path(), by_env()), Phase::Load, &loading).expect("the load succeeds");
    let dev = write(dir.path(), "application-dev.lines", "a = dev\n");
    let reloaded =
        execute(loaded.plan, Phase::Reload, &failing).expect("a reload does not resolve again");

    assert_eq!(selected(&reloaded), names(&["dev"]));
    assert_eq!(
        paths(&reloaded),
        [base, dev],
        "a profile file created after load is read"
    );
}

#[test]
fn a_reload_keeps_a_base_key_selection() {
    let dir = TempDir::new().expect("create a temp dir");
    let root = dir.path().join("application.lines");
    write(dir.path(), "application.lines", "profiles = dev\n");
    let select = Select::first([Selector::BaseKey(Cow::Borrowed("profiles"))]);

    let loaded = execute(
        plan(dir.path(), select),
        Phase::Load,
        &ResolverChain::empty(),
    )
    .expect("the load succeeds");
    std::fs::write(&root, "profiles = eu\n").expect("edit the root");
    let reloaded =
        execute(loaded.plan, Phase::Reload, &ResolverChain::empty()).expect("the reload succeeds");

    assert_eq!(selected(&reloaded), names(&["dev"]));
    assert_eq!(
        reloaded.root,
        table(&[("profiles", "eu")]),
        "the root itself is read again"
    );
}

#[test]
fn reselect_on_reload_selects_again() {
    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.lines", "a = base\n");
    write(dir.path(), "dev.lines", "a = dev env\n");
    write(dir.path(), "prod.lines", "a = prod env\n");
    write(dir.path(), "dev-eu.lines", "b = dev eu\n");
    write(dir.path(), "prod-us.lines", "b = prod us\n");
    let loading = ResolverChain(vec![
        Box::new(Fixed("P", "eu")),
        Box::new(Fixed("ENV", "dev")),
    ]);
    let reloading = ResolverChain(vec![
        Box::new(Fixed("P", "us")),
        Box::new(Fixed("ENV", "prod")),
    ]);
    let plan = plan(dir.path(), by_env()).environment([Selector::Env(Cow::Borrowed("ENV"))]);

    let kept = execute(plan.clone(), Phase::Load, &loading).expect("the load succeeds");
    let kept = execute(kept.plan, Phase::Reload, &reloading).expect("the reload succeeds");
    let reselected =
        execute(plan.reselect_on_reload(), Phase::Load, &loading).expect("the load succeeds");
    let reselected =
        execute(reselected.plan, Phase::Reload, &reloading).expect("the reload succeeds");

    assert_eq!(kept.root, table(&[("a", "dev env"), ("b", "dev eu")]));

    assert_eq!(
        reselected.root,
        table(&[("a", "prod env"), ("b", "prod us")])
    );
    assert_eq!(selected(&reselected), names(&["us"]));
}
