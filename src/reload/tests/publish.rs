//! Committing and publishing: stale, late and racing commits, and reads held across them.

use super::super::ReloadError;
use super::super::live::{Published, Publisher};
use super::*;
use crate::managed::ConfigSnapshot;

#[test]
fn a_commit_after_another_commit_is_stale_and_publishes_nothing() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 2\n");
    let first = fixture.reloader.stage().expect("stage the first reload");
    fixture.write("[server]\nport = 3\n");
    let second = fixture.reloader.stage().expect("stage the second reload");

    first.commit().expect("the first commit wins");

    assert!(matches!(second.commit(), Err(ReloadError::Stale)));
    assert_eq!(*server.get(), Server { port: 2 });
    assert_eq!(fixture.reloader.generation(), 1);
}

#[test]
fn a_binding_added_after_staging_makes_the_commit_stale() {
    let fixture = Fixture::new("[server]\nport = 1\n[client]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 2\n[client]\nport = 2\n");
    let staged = fixture.reloader.stage().expect("stage");
    let client = fixture
        .reloader
        .bind::<Client>("client")
        .expect("bind client");

    assert!(matches!(staged.commit(), Err(ReloadError::Stale)));
    assert_eq!(*server.get(), Server { port: 1 });
    assert_eq!(
        *client.get(),
        Client { port: 1 },
        "bind reads the committed tree"
    );

    fixture.reloader.reload().expect("a fresh stage commits");

    assert_eq!(*server.get(), Server { port: 2 });
    assert_eq!(*client.get(), Client { port: 2 });
}

#[test]
fn a_late_publish_never_overwrites_a_newer_generation() {
    let publisher = Publisher::new(Arc::new(Server { port: 0 }), ConfigSnapshot::default());
    let live = publisher.reader();
    let published = |generation, port| {
        Arc::new(Published::new(
            generation,
            Arc::new(Server { port }),
            ConfigSnapshot::default(),
        ))
    };

    assert!(publisher.publish(published(2, 2)));
    assert!(!publisher.publish(published(1, 1)));

    assert_eq!(*live.get(), Server { port: 2 });
    assert_eq!(live.generation(), 2);
}

#[test]
fn a_reload_staged_while_an_earlier_commit_is_still_publishing_wins() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 2\n");
    let (_, late) = fixture
        .reloader
        .stage()
        .expect("stage the first reload")
        .install()
        .expect("install the first reload");
    fixture.write("[server]\nport = 1\n");
    let summary = fixture.reloader.reload().expect("the second reload");

    for publish in late {
        publish();
    }

    assert_eq!(
        (summary.generation, summary.changed),
        (2, 1),
        "the revert changes the binding"
    );
    assert_eq!(
        fixture
            .reloader
            .get::<u16>("server.port")
            .expect("read the committed tree"),
        1
    );
    assert_eq!(
        *server.get(),
        Server { port: 1 },
        "the late publish of generation 1 is ignored"
    );
}

#[test]
fn reload_retries_when_a_binding_races_it() {
    let fixture = Fixture::new("[server]\nport = 1\n[client]\nport = 1\n");
    let reloader = fixture.reloader.clone();
    let _server = reloader.bind::<Server>("server").expect("bind server");
    let reloads = std::thread::spawn(move || {
        (0..200)
            .map(|_| reloader.reload().map(|_| ()))
            .collect::<Vec<_>>()
    });

    let handles: Vec<_> = (0..200)
        .map(|_| {
            fixture
                .reloader
                .bind::<Client>("client")
                .expect("bind client")
        })
        .collect();
    let results = reloads.join().expect("the reload thread finishes");

    assert_eq!(handles.len(), 200);
    assert!(
        results.iter().all(Result::is_ok),
        "no reload reports Stale: {:?}",
        results.iter().find(|r| r.is_err())
    );
}

#[test]
fn a_returned_commit_shows_values_an_earlier_unpublished_commit_installed() {
    let fixture = Fixture::new("[server]\nport = 1\n[client]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 2\n[client]\nport = 1\n");
    let (_, paused) = fixture
        .reloader
        .stage()
        .expect("stage the first reload")
        .install()
        .expect("install the first reload");
    fixture.write("[server]\nport = 2\n[client]\nport = 3\n");
    let summary = fixture.reloader.reload().expect("the second reload");

    assert_eq!(
        (summary.generation, summary.changed),
        (2, 0),
        "server is unchanged against the installed state"
    );
    assert_eq!(
        *server.get(),
        Server { port: 2 },
        "the returned commit publishes the installed value"
    );

    for publish in paused {
        publish();
    }

    assert_eq!(*server.get(), Server { port: 2 });
}

#[test]
fn an_empty_reload_after_an_unpublished_commit_still_publishes_it() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 2\n");
    let (_, paused) = fixture
        .reloader
        .stage()
        .expect("stage the first reload")
        .install()
        .expect("install the first reload");
    let summary = fixture.reloader.reload().expect("the empty reload");

    assert_eq!(
        (summary.generation, summary.changed),
        (1, 0),
        "nothing changed against the installed state"
    );
    assert_eq!(
        *server.get(),
        Server { port: 2 },
        "the empty reload publishes the installed value"
    );

    drop(paused);
}

#[test]
fn a_guard_held_across_a_commit_keeps_the_value_it_loaded() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");
    let held = server.get();

    fixture.write("[server]\nport = 2\n");
    fixture
        .reloader
        .reload()
        .expect("commit while a guard is held");

    assert_eq!(*held, Server { port: 1 });
    assert_eq!(*server.get(), Server { port: 2 });
}

#[test]
fn a_snapshot_keeps_its_value_after_a_commit() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");
    let taken = server.snapshot();

    fixture.write("[server]\nport = 2\n");
    fixture.reloader.reload().expect("reload");

    assert_eq!(*taken, Server { port: 1 });
    assert_eq!(*server.snapshot(), Server { port: 2 });
}
