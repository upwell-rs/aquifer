//! Reloader behaviour: binding, change detection, failures and commit races.

use std::borrow::Cow;
use std::fs;
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use serde::Deserialize;
use tempfile::TempDir;

use super::live::{Published, publish};
use super::{Changed, Live, ReloadError, Reloader};
use crate::managed::ConfigSnapshot;
use crate::{
    Config, ConfigErrorKind, ConfigManager, Files, ProviderError, Resolver, ResolverChain, Toml,
};

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Server {
    port: u16,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Tuning {
    level: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Client {
    port: u16,
}

/// A resolver whose `PORT` value a test can change between reloads.
#[derive(Clone)]
struct PortResolver(Arc<Mutex<String>>);

impl Resolver for PortResolver {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        let value = self.0.lock().expect("port resolver lock").clone();

        Ok((key == "PORT").then_some(Cow::Owned(value)))
    }
}

/// A config directory with one `application.toml` and a reloader over it.
struct Fixture {
    dir: TempDir,
    reloader: Reloader<Toml>,
}

impl Fixture {
    fn new(contents: &str) -> Self {
        Self::with_resolvers(contents, ResolverChain::empty())
    }

    fn with_resolvers(contents: &str, resolvers: ResolverChain) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("aquifer-reload-")
            .tempdir()
            .expect("create a temp config dir");

        fs::write(dir.path().join("application.toml"), contents).expect("write the config");

        let manager = ConfigManager::builder()
            .formats::<Toml>()
            .resolvers(resolvers)
            .plan(Files::new(dir.path(), "application"))
            .load()
            .expect("initial load");

        Self {
            dir,
            reloader: Reloader::new(manager),
        }
    }

    fn write(&self, contents: &str) {
        fs::write(self.dir.path().join("application.toml"), contents).expect("rewrite the config");
    }
}

#[test]
fn bind_reads_the_committed_value_at_generation_zero() {
    let fixture = Fixture::new("[server]\nport = 1\n");

    let server = fixture
        .reloader
        .bind::<Server>("server")
        .expect("bind server");

    assert_eq!(*server.get(), Server { port: 1 });
    assert_eq!(server.generation(), 0);
    assert_eq!(fixture.reloader.generation(), 0);
}

#[test]
fn bind_fails_for_a_missing_path_without_defaults() {
    let fixture = Fixture::new("[server]\nport = 1\n");

    let bound = fixture.reloader.bind::<Server>("missing");

    assert!(
        matches!(bound, Err(ref error) if matches!(error.kind(), ConfigErrorKind::MissingPath { path } if path == "missing"))
    );
}

#[test]
fn an_all_option_binding_follows_its_table_appearing_and_disappearing() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let tuning = fixture
        .reloader
        .bind::<Tuning>("tuning")
        .expect("bind from an empty table");

    assert_eq!(*tuning.get(), Tuning { level: None });

    fixture.write("[tuning]\nlevel = 3\n");
    fixture.reloader.reload().expect("reload with the table");

    assert_eq!(*tuning.get(), Tuning { level: Some(3) });

    fixture.write("[server]\nport = 1\n");
    fixture.reloader.reload().expect("reload without the table");

    assert_eq!(*tuning.get(), Tuning { level: None });
}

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

#[test]
fn a_late_publish_never_overwrites_a_newer_generation() {
    let live = Live::new(Server { port: 0 }, ConfigSnapshot::default(), 0);
    let cell: Arc<ArcSwap<Published<Server>>> = live.downgrade().upgrade().expect("cell is alive");
    let published = |generation, port| {
        Arc::new(Published {
            generation,
            value: Arc::new(Server { port }),
            snapshot: ConfigSnapshot::default(),
        })
    };

    publish(&cell, &published(2, 2));
    publish(&cell, &published(1, 1));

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

#[derive(Debug, Clone, PartialEq, Deserialize, Config)]
struct Listener {
    #[config(default = "80")]
    port: u16,
    #[config(default = "host:${listener.port}")]
    addr: String,
}

#[test]
fn a_binding_that_only_has_defaults_binds_and_stays_unchanged() {
    let fixture = Fixture::new("[server]\nport = 1\n");
    let listener = fixture
        .reloader
        .bind::<Listener>("listener")
        .expect("bind from defaults");

    let staged = fixture.reloader.stage().expect("stage");

    assert_eq!(
        *listener.get(),
        Listener {
            port: 80,
            addr: "host:80".into()
        }
    );
    assert!(
        staged.changed().is_empty(),
        "a default referencing a sibling default is stable"
    );
    assert!(staged.is_empty());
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
