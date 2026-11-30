//! Composition: `Chain`, `Sources`, `BoxedPlan` and `Plans`.

use std::sync::{Arc, Mutex};

use super::engine::{Counting, load, origins, scripted};
use super::table;
use crate::WatchHint;
use crate::format::Nil;
use crate::managed::ConfigError;
use crate::sources::{
    BoxedPlan, Chain, Flow, Nothing, Plan, Plans, Requests, Round, Single, Source, Sources,
};

/// What one round of a scripted plan saw: its index and how many reads its previous round
/// made.
type Seen = Arc<Mutex<Vec<(usize, usize)>>>;

/// A plan that pushes `source` in round 0, continues once, and records what each round saw.
fn two_rounds(source: Counting, seen: &Seen) -> super::engine::Scripted {
    let seen = Arc::clone(seen);

    scripted(move |round, requests| {
        seen.lock()
            .expect("lock")
            .push((round.index(), round.previous().len()));

        if round.index() == 0 {
            requests.push(source.clone());

            return Ok(Flow::Continue);
        }

        Ok(Flow::Done)
    })
}

#[test]
fn chain_runs_a_then_b_and_b_wins() {
    let a = Counting::new("a", &[("name", "a"), ("only_a", "1")]);
    let b = Counting::new("b", &[("name", "b")]);

    let run = load(Chain::new(Single(a), Single(b))).expect("the run succeeds");

    assert_eq!(run.root, table(&[("name", "b"), ("only_a", "1")]));
    assert_eq!(origins(&run), ["a", "b"]);
}

#[test]
fn chain_gives_b_its_own_index_and_previous_and_shows_it_a_merged() {
    let a_seen = Seen::default();
    let b_seen = Seen::default();
    let merged = Arc::new(Mutex::new(None));

    let b = {
        let inner = two_rounds(Counting::new("b", &[("b", "2")]), &b_seen);
        let merged = Arc::clone(&merged);

        scripted(move |round, requests| {
            if round.index() == 0 {
                *merged.lock().expect("lock") = Some(round.merged().clone());
            }

            inner.clone().round(round, requests)
        })
    };

    let run = load(Chain::new(
        two_rounds(Counting::new("a", &[("a", "1")]), &a_seen),
        b,
    ))
    .expect("the run succeeds");

    assert_eq!(*a_seen.lock().expect("lock"), [(0, 0), (1, 1)]);
    assert_eq!(
        *b_seen.lock().expect("lock"),
        [(0, 0), (1, 1)],
        "b counts its rounds from 0 and starts with no previous reads"
    );
    assert_eq!(
        *merged.lock().expect("lock"),
        Some(table(&[("a", "1")])),
        "b sees what a merged"
    );
    assert_eq!(origins(&run), ["a", "b"]);
}

#[test]
fn chain_starts_b_in_the_same_round_after_an_empty_plan() {
    let seen = Seen::default();

    let first = load(Chain::new(
        Nothing,
        two_rounds(Counting::new("b", &[("b", "2")]), &seen),
    ))
    .expect("the run succeeds");
    let again = load(first.plan).expect("the stored chain runs again");

    assert_eq!(
        *seen.lock().expect("lock"),
        [(0, 0), (1, 1), (0, 0), (1, 1)],
        "a stored chain starts over from its first plan"
    );
    assert_eq!(origins(&again), ["b"]);
}

#[test]
fn sources_requests_each_in_one_round_in_order() {
    let a = Counting::new("a", &[("name", "a")]);
    let b = Counting::new("b", &[("name", "b")]);
    let sources: Vec<Arc<dyn Source>> = vec![Arc::new(a.clone()), Arc::new(b.clone())];

    let run = load(Sources(sources)).expect("the run succeeds");

    assert_eq!(run.root, table(&[("name", "b")]));
    assert_eq!(origins(&run), ["a", "b"]);
    assert_eq!((a.reads(), b.reads()), (1, 1));
}

#[test]
fn plans_run_in_order_each_from_its_own_round_zero() {
    let seen = Seen::default();
    let plans = Plans(vec![
        BoxedPlan::new(two_rounds(Counting::new("a", &[("name", "a")]), &seen)),
        BoxedPlan::new(Nothing),
        BoxedPlan::new(two_rounds(Counting::new("b", &[("name", "b")]), &seen)),
    ]);

    let first = load(plans).expect("the run succeeds");
    let again = load(first.plan).expect("the stored plans run again");

    assert_eq!(again.root, table(&[("name", "b")]));
    assert_eq!(origins(&again), ["a", "b"]);
    assert_eq!(
        *seen.lock().expect("lock"),
        [
            (0, 0),
            (1, 1),
            (0, 0),
            (1, 1),
            (0, 0),
            (1, 1),
            (0, 0),
            (1, 1)
        ]
    );
}

#[test]
fn empty_plans_merge_nothing() {
    let run = load(Plans::default()).expect("the run succeeds");

    assert!(run.origins.is_empty());
}

#[test]
fn a_boxed_plan_clones_its_state() {
    let source = Counting::new("boxed", &[("a", "1")]);

    let boxed = BoxedPlan::new(Single(source.clone()));
    let first = load(boxed.clone()).expect("the original runs");
    let second = load(boxed).expect("the clone runs");

    assert_eq!(origins(&first), ["boxed"]);
    assert_eq!(origins(&second), ["boxed"]);
    assert_eq!(source.reads(), 2);
}

/// What happened in a chain, in order: the run's round numbers and what its plans saw.
type Log = Arc<Mutex<Vec<String>>>;

/// Logs the run's round number, then runs `inner`, so a log shows which round each plan ran in.
#[derive(Clone)]
struct Rounds<P> {
    inner: P,
    log: Log,
}

impl<P: Plan<Nil>> Plan<Nil> for Rounds<P> {
    fn round(
        &mut self,
        round: &Round<'_, Nil>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        self.log
            .lock()
            .expect("lock")
            .push(format!("round {}", round.index()));

        self.inner.round(round, requests)
    }
}

/// A one-round first plan that logs `a` and pushes `source`, if any.
fn first(log: &Log, source: Option<Counting>) -> super::engine::Scripted {
    let log = Arc::clone(log);

    scripted(move |_, requests| {
        log.lock().expect("lock").push("a".to_string());

        if let Some(source) = &source {
            requests.push(source.clone());
        }

        Ok(Flow::Done)
    })
}

/// A one-round second plan that logs its own round number and the merged tree it saw.
fn second(log: &Log) -> super::engine::Scripted {
    let log = Arc::clone(log);

    scripted(move |round, _| {
        log.lock()
            .expect("lock")
            .push(format!("b {} sees {:?}", round.index(), round.merged()));

        Ok(Flow::Done)
    })
}

#[test]
fn chain_starts_b_after_a_s_last_requests_so_b_sees_them_merged() {
    let log = Log::default();
    let a_source = Counting::new("a", &[("from_a", "1")]);

    let chain = Rounds {
        inner: Chain::new(first(&log, Some(a_source)), second(&log)),
        log: Arc::clone(&log),
    };

    load(chain).expect("the run succeeds");

    assert_eq!(
        *log.lock().expect("lock"),
        [
            "round 0".to_string(),
            "a".to_string(),
            "round 1".to_string(),
            format!("b 0 sees {:?}", table(&[("from_a", "1")])),
        ],
        "b runs in the round after a's last requests and sees them merged"
    );
}

#[test]
fn chain_starts_b_in_the_same_round_when_a_only_watched() {
    let log = Log::default();
    let conf_d = WatchHint::Dir("conf.d".into());
    let watching = {
        let conf_d = conf_d.clone();

        scripted(move |_, requests| {
            requests.watch(conf_d.clone());

            Ok(Flow::Done)
        })
    };

    let chain = Rounds {
        inner: Chain::new(watching, second(&log)),
        log: Arc::clone(&log),
    };

    let run = load(chain).expect("the run succeeds");

    assert_eq!(
        *log.lock().expect("lock"),
        ["round 0".to_string(), format!("b 0 sees {:?}", table(&[]))],
        "watching is no request, so it costs no round"
    );
    assert_eq!(run.watch, [conf_d]);
}

#[test]
fn chain_starts_b_in_the_same_round_when_a_requested_nothing() {
    let log = Log::default();

    let chain = Rounds {
        inner: Chain::new(first(&log, None), second(&log)),
        log: Arc::clone(&log),
    };

    load(chain).expect("the run succeeds");

    assert_eq!(
        *log.lock().expect("lock"),
        [
            "round 0".to_string(),
            "a".to_string(),
            format!("b 0 sees {:?}", table(&[])),
        ],
        "a plan that requested nothing costs no round"
    );
}
