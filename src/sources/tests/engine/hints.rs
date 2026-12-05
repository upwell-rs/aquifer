//! Watch hints: what a run records for a watcher, on success and on failure.

use std::path::PathBuf;

use super::{Absent, Counting, attempt, scripted};
use crate::WatchHint;
use crate::managed::ConfigErrorKind;
use crate::sources::Flow;
use crate::sources::origin::Presence;

fn file(name: &str) -> WatchHint {
    WatchHint::File(PathBuf::from(name))
}

fn dir(name: &str) -> WatchHint {
    WatchHint::Dir(PathBuf::from(name))
}

#[test]
fn every_requested_source_is_watched_once_whether_or_not_it_is_present() {
    let base = Counting::new("base", &[("a", "1")]);
    let dev = Absent::new("dev", Presence::Optional);

    let plan = scripted(move |_, requests| {
        requests.push(base.clone());
        requests.push(dev.clone());
        requests.probe(base.clone());

        Ok(Flow::Done)
    });

    let run = attempt(plan).expect("the run succeeds");

    assert_eq!(run.watch, [file("base"), file("dev")]);
}

#[test]
fn what_a_plan_watches_is_recorded_before_the_round_s_reads() {
    let base = Counting::new("base", &[("a", "1")]);

    let plan = scripted(move |_, requests| {
        requests.push(base.clone());
        requests.watch(dir("conf.d"));
        requests.watch(dir("conf.d"));

        Ok(Flow::Done)
    });

    let run = attempt(plan).expect("the run succeeds");

    assert_eq!(run.watch, [dir("conf.d"), file("base")]);
}

#[test]
fn a_run_failing_on_a_missing_source_reports_the_hints_up_to_and_including_it() {
    let base = Counting::new("base", &[("a", "1")]);
    let include = Absent::new("include", Presence::Required);
    let after = Counting::new("after", &[("b", "2")]);

    let plan = scripted(move |round, requests| {
        if round.index() == 0 {
            requests.push(base.clone());

            return Ok(Flow::Continue);
        }

        requests.push(include.clone());
        requests.push(after.clone());

        Ok(Flow::Done)
    });

    let failed = attempt(plan)
        .err()
        .expect("the missing include fails the run");

    assert!(matches!(
        failed.error.kind(),
        ConfigErrorKind::MissingSource { .. }
    ));
    assert_eq!(
        failed.watch,
        [file("base"), file("include")],
        "the missing file is watched, the unread one after it is not"
    );
}

#[test]
fn a_failing_round_still_reports_what_it_watched_but_not_what_it_queued() {
    let base = Counting::new("base", &[("a", "1")]);
    let queued = Counting::new("queued", &[("b", "2")]);

    let plan = scripted(move |round, requests| {
        if round.index() == 0 {
            requests.push(base.clone());

            return Ok(Flow::Continue);
        }

        requests.watch(dir("conf.d"));
        requests.push(queued.clone());

        Err(ConfigErrorKind::UnknownProbe.into())
    });

    let failed = attempt(plan).err().expect("the round fails the run");

    assert!(matches!(failed.error.kind(), ConfigErrorKind::UnknownProbe));
    assert_eq!(failed.watch, [file("base"), dir("conf.d")]);
}
