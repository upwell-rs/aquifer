use std::sync::{Arc, Mutex};

use super::{Counting, load, origins, scripted};
use crate::ConfigValue;
use crate::managed::ConfigErrorKind;
use crate::sources::Flow;
use crate::sources::plan::Probe;
use crate::sources::tests::table;

#[test]
fn a_probe_merges_only_when_layered() {
    let probed = Counting::new("probed", &[("a", "1")]);
    let held = Arc::new(Mutex::new(None::<Probe>));

    let plan = {
        let probed = probed.clone();

        scripted(move |round, requests| {
            let mut held = held.lock().expect("lock");

            match round.index() {
                0 => {
                    *held = Some(requests.probe(probed.clone()));

                    Ok(Flow::Continue)
                }
                _ => {
                    requests.layer(held.expect("probed in round 0"));

                    Ok(Flow::Done)
                }
            }
        })
    };

    let unlayered = load(scripted({
        let probed = probed.clone();

        move |_, requests| {
            requests.probe(probed.clone());

            Ok(Flow::Done)
        }
    }))
    .expect("the run succeeds");
    let layered = load(plan).expect("the run succeeds");

    assert_eq!(
        unlayered.root,
        ConfigValue::Table(Vec::new()),
        "a probe alone merges nothing"
    );
    assert!(unlayered.origins.is_empty());

    assert_eq!(layered.root, table(&[("a", "1")]));
    assert_eq!(origins(&layered), ["probed"]);
}

#[test]
fn a_layered_probe_is_not_read_again() {
    let probed = Counting::new("probed", &[("a", "1")]);

    let plan = {
        let probed = probed.clone();

        scripted(move |_, requests| {
            let probe = requests.probe(probed.clone());

            requests.layer(probe);

            Ok(Flow::Done)
        })
    };

    load(plan).expect("the run succeeds");

    assert_eq!(probed.reads(), 1);
}

#[test]
fn a_probe_layered_twice_is_two_layers() {
    let base = Counting::new("base", &[("a", "base")]);
    let middle = Counting::new("middle", &[("a", "middle")]);

    let plan = scripted(move |_, requests| {
        let probe = requests.probe(base.clone());

        requests.layer(probe);
        requests.push(middle.clone());
        requests.layer(probe);

        Ok(Flow::Done)
    });

    let run = load(plan).expect("the run succeeds");

    assert_eq!(
        run.root,
        table(&[("a", "base")]),
        "the second layer of the probe wins over the push"
    );
    assert_eq!(origins(&run), ["base", "middle", "base"]);
}

#[test]
fn a_probe_from_another_run_is_unknown() {
    let probed = Counting::new("probed", &[("a", "1")]);
    let kept = Arc::new(Mutex::new(None::<Probe>));

    let plan = scripted(move |_, requests| {
        let mut kept = kept.lock().expect("lock");

        match *kept {
            None => *kept = Some(requests.probe(probed.clone())),
            Some(stale) => requests.layer(stale),
        }

        Ok(Flow::Done)
    });

    load(plan.clone()).expect("the first run only probes");
    let error = load(plan)
        .err()
        .expect("layering the first run's probe fails");

    assert!(
        matches!(error.kind(), ConfigErrorKind::UnknownProbe),
        "{error:?}"
    );
}
