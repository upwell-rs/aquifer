use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::{Absent, Counting, load, origins, scripted};
use crate::format::Nil;
use crate::sources::engine::run;
use crate::sources::origin::{Origin, Presence};
use crate::sources::tests::table;
use crate::sources::{Flow, Memory, Phase, Probe};
use crate::{ConfigValue, MapResolver, ResolverChain};

/// What a read looked like to the plan: its origin, its value, and whether it was a probe.
type Seen = (Origin, Option<ConfigValue>, Option<Probe>);

#[test]
fn previous_lists_the_last_rounds_reads_in_request_order() {
    let pushed = Counting::new("pushed", &[("a", "1")]);
    let probed = Counting::new("probed", &[("b", "2")]);
    let absent = Absent::new("absent", Presence::Optional);
    let seen = Arc::new(Mutex::new(Vec::<Vec<Seen>>::new()));

    let plan = {
        let seen = Arc::clone(&seen);

        scripted(move |round, requests| {
            let reads = round
                .previous()
                .iter()
                .map(|read| (read.origin().clone(), read.value().cloned(), read.probe()))
                .collect();

            seen.lock().expect("lock").push(reads);

            match round.index() {
                0 => {
                    requests.push(pushed.clone());
                    requests.probe(probed.clone());
                    requests.push(absent.clone());

                    Ok(Flow::Continue)
                }
                1 => Ok(Flow::Continue),
                _ => Ok(Flow::Done),
            }
        })
    };

    load(plan).expect("the run succeeds");

    let seen = seen.lock().expect("lock");

    assert!(seen[0].is_empty(), "round 0 has no previous round");
    assert_eq!(seen[1].len(), 3);
    assert_eq!(
        (&seen[1][0].0, &seen[1][0].1, seen[1][0].2.is_some()),
        (
            &Origin::File(PathBuf::from("pushed")),
            &Some(table(&[("a", "1")])),
            false
        ),
        "a push is shown without a probe handle"
    );
    assert_eq!(
        (&seen[1][1].0, &seen[1][1].1, seen[1][1].2.is_some()),
        (
            &Origin::File(PathBuf::from("probed")),
            &Some(table(&[("b", "2")])),
            true
        ),
        "a probe is shown with its handle"
    );
    assert_eq!(
        (&seen[1][2].0, &seen[1][2].1),
        (&Origin::File(PathBuf::from("absent")), &None),
        "an absent optional source is shown without a value"
    );
    assert!(seen[2].is_empty(), "round 1 requested nothing");
}

#[test]
fn a_previous_probe_can_be_layered() {
    let probed = Counting::new("probed", &[("a", "1")]);

    let plan = scripted(move |round, requests| {
        if round.index() == 0 {
            requests.probe(probed.clone());

            return Ok(Flow::Continue);
        }

        let probe = round.previous()[0].probe().expect("a probe");

        requests.layer(probe);

        Ok(Flow::Done)
    });

    let run = load(plan).expect("the run succeeds");

    assert_eq!(run.root, table(&[("a", "1")]));
    assert_eq!(origins(&run), ["probed"]);
}

#[test]
fn merged_shows_every_earlier_layer_but_not_this_rounds() {
    let first = Counting::new("first", &[("a", "1")]);
    let second = Counting::new("second", &[("b", "2")]);
    let seen = Arc::new(Mutex::new(Vec::new()));

    let plan = {
        let seen = Arc::clone(&seen);

        scripted(move |round, requests| {
            seen.lock().expect("lock").push(round.merged().clone());

            match round.index() {
                0 => requests.push(first.clone()),
                1 => requests.push(second.clone()),
                _ => return Ok(Flow::Done),
            }

            Ok(Flow::Continue)
        })
    };

    load(plan).expect("the run succeeds");

    assert_eq!(
        *seen.lock().expect("lock"),
        [
            ConfigValue::Table(Vec::new()),
            table(&[("a", "1")]),
            table(&[("a", "1"), ("b", "2")]),
        ]
    );
}

#[test]
fn get_deserializes_a_path_of_a_tree_with_placeholders_resolved() {
    let tree = table(&[("name", "${NAME}"), ("port", "${base}")]);
    let resolvers = ResolverChain(vec![Box::new(MapResolver(HashMap::from([(
        "NAME".to_string(),
        "aquifer".to_string(),
    )])))]);
    let seen = Arc::new(Mutex::new(None));

    let plan = {
        let seen = Arc::clone(&seen);
        let tree = ConfigValue::Table(vec![
            ("base".to_string(), ConfigValue::Int(8080)),
            ("app".to_string(), tree.clone()),
        ]);

        scripted(move |round, _| {
            let name = round.get::<String>(&tree, "app.name")?;
            let port = round.get::<u16>(&tree, "app.port")?;
            let absent = round.get::<String>(&tree, "app.absent")?;

            *seen.lock().expect("lock") = Some((name, port, absent));

            Ok(Flow::Done)
        })
    };

    run::<Nil, _>(plan, Phase::Load, &resolvers, None).expect("the run succeeds");

    assert_eq!(
        *seen.lock().expect("lock"),
        Some((Some("aquifer".to_string()), Some(8080), None))
    );
}

#[test]
fn layer_without_drops_a_top_level_key_from_that_layer_only() {
    let probed = Memory::tree(ConfigValue::Table(vec![
        ("include".to_string(), ConfigValue::Array(Vec::new())),
        (
            "app".to_string(),
            ConfigValue::Table(vec![("include".to_string(), ConfigValue::Bool(true))]),
        ),
    ]));
    let below = Counting::new("below", &[("include", "kept")]);

    let plan = scripted(move |_, requests| {
        let probe = requests.probe(probed.clone());

        requests.push(below.clone());
        requests.layer_without(probe, "include");
        requests.layer(probe);

        Ok(Flow::Done)
    });

    let without_only = scripted({
        let probed = Memory::tree(table(&[("include", "x"), ("a", "1")]));
        let below = Counting::new("below", &[("include", "kept")]);

        move |_, requests| {
            let probe = requests.probe(probed.clone());

            requests.push(below.clone());
            requests.layer_without(probe, "include");

            Ok(Flow::Done)
        }
    });

    let both = load(plan).expect("the run succeeds");
    let without = load(without_only).expect("the run succeeds");

    assert_eq!(
        without.root,
        table(&[("include", "kept"), ("a", "1")]),
        "the key is removed from the layer, not from what is below it"
    );
    assert_eq!(origins(&without), ["below", "<in-memory>"]);
    assert_eq!(
        both.root.get_path("include"),
        Some(&ConfigValue::Array(Vec::new())),
        "the probe itself keeps the key for a later plain layer"
    );
    assert_eq!(
        both.root.get_path("app.include"),
        Some(&ConfigValue::Bool(true)),
        "only the top-level key is removed"
    );
}
