use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::{Absent, Counting, Failing, load, origins, scripted};
use crate::format::Nil;
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::sources::engine::{MAX_ROUNDS, run};
use crate::sources::origin::{Origin, Presence};
use crate::sources::tests::table;
use crate::sources::{Flow, Nothing, Phase, Single};
use crate::{ConfigValue, MapResolver, ResolverChain};

#[test]
fn pushes_merge_in_request_order() {
    let base = Counting::new("base", &[("name", "base"), ("port", "1")]);
    let profile = Counting::new("profile", &[("port", "2")]);

    let plan = scripted(move |_, requests| {
        requests.push(base.clone());
        requests.push(profile.clone());

        Ok(Flow::Done)
    });

    let run = load(plan).expect("the run succeeds");

    assert_eq!(run.root, table(&[("name", "base"), ("port", "2")]));
    assert_eq!(origins(&run), ["base", "profile"]);
}

#[test]
fn requests_are_read_after_the_round_returns() {
    let source = Counting::new("deferred", &[("a", "1")]);
    let seen_inside = Arc::new(Mutex::new(Vec::new()));

    let plan = {
        let source = source.clone();
        let seen_inside = Arc::clone(&seen_inside);

        scripted(move |round, requests| {
            requests.push(source.clone());
            seen_inside.lock().expect("lock").push(source.reads());

            Ok(if round.index() == 0 {
                Flow::Continue
            } else {
                Flow::Done
            })
        })
    };

    load(plan).expect("the run succeeds");

    assert_eq!(
        *seen_inside.lock().expect("lock"),
        [0, 1],
        "each round's push is read only after the round returns"
    );
    assert_eq!(source.reads(), 2);
}

#[test]
fn a_done_round_still_handles_its_requests() {
    let source = Counting::new("last", &[("a", "1")]);

    let plan = scripted(move |_, requests| {
        requests.push(source.clone());

        Ok(Flow::Done)
    });

    let run = load(plan).expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "1")]));
}

#[test]
fn a_plan_still_continuing_after_max_rounds_fails() {
    let rounds = Arc::new(AtomicUsize::new(0));

    let plan = {
        let rounds = Arc::clone(&rounds);

        scripted(move |_, _| {
            rounds.fetch_add(1, Ordering::SeqCst);

            Ok(Flow::Continue)
        })
    };

    let error = load(plan).err().expect("an endless plan fails");

    assert_eq!(MAX_ROUNDS, 64);
    assert!(
        matches!(error.kind(), ConfigErrorKind::RoundLimit { limit: 64 }),
        "{error:?}"
    );
    assert_eq!(rounds.load(Ordering::SeqCst), 64);
}

#[test]
fn round_index_and_phase_reach_the_plan() {
    let seen = Arc::new(Mutex::new(Vec::new()));

    let plan = {
        let seen = Arc::clone(&seen);

        scripted(move |round, _| {
            seen.lock()
                .expect("lock")
                .push((round.index(), round.phase()));

            Ok(if round.index() < 2 {
                Flow::Continue
            } else {
                Flow::Done
            })
        })
    };

    run::<Nil, _>(plan, Phase::Reload, &ResolverChain::empty(), None).expect("the run succeeds");

    assert_eq!(
        *seen.lock().expect("lock"),
        [(0, Phase::Reload), (1, Phase::Reload), (2, Phase::Reload)]
    );
}

#[test]
fn an_absent_required_source_is_missing_source() {
    let plan = scripted(|_, requests| {
        requests.push(Absent::new("required", Presence::Required));

        Ok(Flow::Done)
    });

    let error = load(plan).err().expect("an absent required source fails");

    assert!(
        matches!(error.kind(), ConfigErrorKind::MissingSource { origin: Origin::File(path) } if path.as_os_str() == "required"),
        "{error:?}"
    );
}

#[test]
fn an_absent_optional_source_is_skipped() {
    let present = Counting::new("present", &[("a", "1")]);

    let plan = scripted(move |_, requests| {
        requests.push(Absent::new("optional", Presence::Optional));
        requests.push(present.clone());

        Ok(Flow::Done)
    });

    let run = load(plan).expect("an absent optional source is skipped");

    assert_eq!(run.root, table(&[("a", "1")]));
    assert_eq!(origins(&run), ["present"]);
}

#[test]
fn resolve_reads_the_chain() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let resolvers = ResolverChain(vec![Box::new(MapResolver(HashMap::from([(
        "SELECT".to_string(),
        "dev".to_string(),
    )])))]);

    let plan = {
        let seen = Arc::clone(&seen);

        scripted(move |round, _| {
            let mut seen = seen.lock().expect("lock");

            seen.push(round.resolve("SELECT")?.map(Cow::into_owned));
            seen.push(round.resolve("UNSET")?.map(Cow::into_owned));

            Ok(Flow::Done)
        })
    };

    run::<Nil, _>(plan, Phase::Load, &resolvers, None).expect("the run succeeds");

    assert_eq!(*seen.lock().expect("lock"), [Some("dev".to_string()), None]);
}

#[test]
fn resolve_failure_is_a_provider_error() {
    let resolvers = ResolverChain(vec![Box::new(Failing)]);

    let plan = scripted(|round, _| {
        round.resolve("SELECT")?;

        Ok(Flow::Done)
    });

    let error = run::<Nil, _>(plan, Phase::Load, &resolvers, None)
        .map_err(ConfigError::from)
        .err()
        .expect("a failing resolver fails the run");

    assert!(
        matches!(error.kind(), ConfigErrorKind::Provider { key, .. } if key == "SELECT"),
        "{error:?}"
    );
}

#[test]
fn nothing_merges_nothing() {
    let run = load(Nothing).expect("the run succeeds");

    assert_eq!(run.root, ConfigValue::Table(Vec::new()));
    assert!(run.origins.is_empty());
}

#[test]
fn single_pushes_its_source_once_per_run() {
    let source = Counting::new("single", &[("a", "1")]);

    let plan = Single(source.clone());

    let first = load(plan.clone()).expect("the first run succeeds");
    let second = load(first.plan).expect("the second run succeeds");

    assert_eq!(second.root, table(&[("a", "1")]));
    assert_eq!(origins(&second), ["single"]);
    assert_eq!(source.reads(), 2, "one read per run");
}
