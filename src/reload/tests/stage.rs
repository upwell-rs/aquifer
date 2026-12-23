//! Staging a reload: what it diffs, what counts as changed and what fails it.

use super::super::{Changed, ReloadError};
use super::*;

#[test]
fn a_required_binding_whose_table_disappears_fails_the_reload() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let _server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[other]\nport = 1\n");

    assert!(fixture.reloader.stage().is_err());
}

#[test]
fn an_unchanged_reload_is_empty_and_keeps_the_generation() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let _server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    let staged = fixture.reloader.stage().expect("stage");

    assert!(staged.is_empty());
    assert!(staged.changed().is_empty());

    let summary = staged.commit().expect("commit");

    assert_eq!((summary.generation, summary.changed), (0, 0));
    assert_eq!(fixture.reloader.generation(), 0);
}

#[test]
fn an_edit_to_another_path_changes_no_binding_but_is_committed() {
    let fixture = Fixture::new("[server]\nport = 1\n[client]\nport = 2\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 1\n[client]\nport = 3\n");
    let staged = fixture.reloader.stage().expect("stage");

    assert!(staged.changed().is_empty());
    assert!(!staged.is_empty(), "the tree itself changed");
    assert_eq!(
        staged
            .get::<u16>("client.port")
            .expect("read the candidate"),
        3
    );

    staged.commit().expect("commit");

    assert_eq!(
        fixture
            .reloader
            .get::<u16>("client.port")
            .expect("read the committed tree"),
        3
    );
    assert_eq!(fixture.reloader.generation(), 1);
    assert_eq!(
        server.generation(),
        0,
        "an unchanged binding is not republished"
    );
}

#[test]
fn an_edited_binding_is_staged_and_published_on_commit() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    fixture.write("[server]\nport = 2\n");
    let staged = fixture.reloader.stage().expect("stage");

    assert_eq!(
        staged.changed(),
        [Changed {
            path: "server".into(),
            type_name: "Server"
        }]
    );
    assert_eq!(
        staged.value::<Server>("server").as_deref(),
        Some(&Server { port: 2 })
    );
    assert_eq!(
        *server.get(),
        Server { port: 1 },
        "nothing is published before commit"
    );

    let summary = staged.commit().expect("commit");

    assert_eq!((summary.generation, summary.changed), (1, 1));
    assert_eq!(*server.get(), Server { port: 2 });
    assert_eq!(server.generation(), 1);
}

#[test]
fn a_changed_placeholder_value_marks_its_binding_changed() {
    let port = Arc::new(Mutex::new("1".to_string()));
    let resolvers = ResolverChain(vec![Box::new(PortResolver(Arc::clone(&port)))]);
    let fixture = Fixture::with_resolvers("[server]\nport = \"${PORT}\"\n", resolvers);
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    *port.lock().expect("port lock") = "2".to_string();
    let summary = fixture.reloader.reload().expect("reload");

    assert_eq!(summary.changed, 1);
    assert_eq!(*server.get(), Server { port: 2 });
}

#[test]
fn an_unchanged_placeholder_value_leaves_its_binding_unchanged() {
    let port = Arc::new(Mutex::new("1".to_string()));
    let resolvers = ResolverChain(vec![Box::new(PortResolver(Arc::clone(&port)))]);
    let fixture = Fixture::with_resolvers("[server]\nport = \"${PORT}\"\n", resolvers);
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    let summary = fixture.reloader.reload().expect("reload");

    assert_eq!(summary.changed, 0);
    assert_eq!(server.generation(), 0);
}

#[test]
fn a_failing_binding_aborts_the_stage_and_publishes_nothing() {
    let fixture = Fixture::new("[server]\nport = 1\n[client]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");
    let client = fixture
        .reloader
        .bind::<Client>("client")
        .expect("bind client");

    fixture.write("[server]\nport = 2\n[client]\nport = \"not a port\"\n");
    let staged = fixture.reloader.stage();

    assert!(
        matches!(staged, Err(ReloadError::Bind { ref path, type_name: "Client", .. }) if path == "client")
    );
    assert_eq!(*server.get(), Server { port: 1 });
    assert_eq!(*client.get(), Client { port: 1 });
    assert_eq!(fixture.reloader.generation(), 0);
}

#[test]
fn a_dropped_handle_is_no_longer_reloaded() {
    let fixture = Fixture::new("[server]\nport = 1\n[client]\nport = 1\n");
    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");
    drop(
        fixture
            .reloader
            .bind::<Client>("client")
            .expect("bind client"),
    );

    fixture.write("[server]\nport = 2\n[client]\nport = \"not a port\"\n");
    let summary = fixture
        .reloader
        .reload()
        .expect("the dropped client binding is skipped");

    assert_eq!(summary.changed, 1);
    assert_eq!(*server.get(), Server { port: 2 });
}

#[test]
fn value_with_the_wrong_type_is_none() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let _server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    let staged = fixture.reloader.stage().expect("stage");

    assert_eq!(staged.value::<Client>("server"), None);
    assert_eq!(staged.value::<Server>("client"), None);
    assert_eq!(
        staged.value::<Server>("server").as_deref(),
        Some(&Server { port: 1 })
    );
}
