//! The reloader's origins and watch hints: what it watches after a commit, and after a failed
//! reload until the next commit. The plan below reads `Lines` files, so these run in every
//! feature combination.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use super::Reloader;
use crate::format::ConfigFormats;
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::reload::ReloadError;
use crate::sources::tests::{Lines, write};
use crate::sources::{File, Flow, Origin, Plan, Requests, Round};
use crate::{
    Config, ConfigManager, ProviderError, ReloadTarget, Resolver, ResolverChain, WatchHint,
};

/// The name of an optional file for [`Including`] to read, switched between reloads without
/// changing the tree.
#[derive(Clone, Default)]
struct Extra(Arc<Mutex<Option<String>>>);

impl Extra {
    fn set(&self, name: &str) {
        *self.0.lock().expect("lock") = Some(name.to_string());
    }
}

impl Resolver for Extra {
    fn resolve(&self, key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        let name = self.0.lock().expect("lock").clone();

        Ok(name.filter(|_| key == "EXTRA").map(Cow::Owned))
    }
}

/// Reads `application.lines`, then the required file its `include` key names and the optional
/// file the `EXTRA` key resolves to, if any.
#[derive(Clone)]
struct Including(PathBuf);

/// Its files name their format, so it runs under any set.
impl<S: ConfigFormats> Plan<S> for Including {
    fn round(
        &mut self,
        round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        if round.index() == 0 {
            requests.push(File::new(self.0.join("application.lines"), Lines));

            return Ok(Flow::Continue);
        }

        if let Some(include) = round.get::<String>(round.merged(), "include")? {
            requests.push(File::new(self.0.join(include), Lines));
        }

        if let Some(extra) = round.resolve("EXTRA")? {
            requests.push(File::new(self.0.join(extra.as_ref()), Lines).optional());
        }

        Ok(Flow::Done)
    }
}

/// Read natively, so these tests need no serde; under `serde-blanket`, where it cannot keep
/// `codec = manual`, through the blanket impl.
#[derive(Debug, Config)]
#[cfg_attr(not(feature = "serde-blanket"), config(codec = manual))]
#[cfg_attr(feature = "serde-blanket", derive(serde::Deserialize))]
struct Port {
    port: u16,
}

#[cfg(not(feature = "serde-blanket"))]
impl crate::Codec for Port {
    fn decode<R: crate::Resolve>(
        mut reader: crate::ConfigReader<'_, '_, R>,
    ) -> Result<Self, crate::TemplateError> {
        Ok(Self {
            port: reader.get("port")?,
        })
    }
}

/// A directory with `application.lines` and a reloader over [`Including`] it.
struct Fixture {
    dir: TempDir,
    extra: Extra,
    reloader: Reloader<(Lines,)>,
}

impl Fixture {
    fn new(base: &str) -> Self {
        let dir = TempDir::new().expect("create a temp dir");
        let extra = Extra::default();

        write(dir.path(), "application.lines", base);

        let manager = ConfigManager::builder()
            .formats::<(Lines,)>()
            .resolvers(ResolverChain(vec![Box::new(extra.clone())]))
            .plan(Including(dir.path().to_path_buf()))
            .load()
            .expect("the load succeeds");

        Self {
            dir,
            extra,
            reloader: Reloader::new(manager),
        }
    }

    fn write(&self, name: &str, text: &str) {
        write(self.dir.path(), name, text);
    }

    fn file(&self, name: &str) -> WatchHint {
        WatchHint::File(self.dir.path().join(name))
    }

    fn committed_hints(&self) -> Vec<WatchHint> {
        self.reloader.shared.state.load().watch.to_vec()
    }
}

#[test]
fn sources_and_hints_follow_the_committed_run() {
    let fixture = Fixture::new("name = a\n");
    let loaded = (fixture.reloader.sources(), fixture.reloader.watch_hints());

    fixture.write("application.lines", "include = more.lines\n");
    fixture.write("more.lines", "b = 1\n");
    fixture.reloader.reload().expect("the reload commits");

    assert_eq!(
        loaded,
        (
            vec![Origin::File(fixture.dir.path().join("application.lines"))],
            vec![fixture.file("application.lines")]
        )
    );
    assert_eq!(
        fixture.reloader.sources(),
        ["application.lines", "more.lines"].map(|name| Origin::File(fixture.dir.path().join(name)))
    );
    assert_eq!(
        fixture.reloader.watch_hints(),
        [
            fixture.file("application.lines"),
            fixture.file("more.lines")
        ]
    );
}

#[test]
fn a_failed_reload_after_a_success_adds_its_hints_beside_the_committed_ones() {
    let fixture = Fixture::new("name = a\n");

    fixture.write("application.lines", "name = b\n");
    fixture.reloader.reload().expect("the first reload commits");
    fixture.write("application.lines", "name = b\ninclude = missing.lines\n");
    let failed = fixture.reloader.reload();

    assert!(
        matches!(&failed, Err(ReloadError::Load(error)) if matches!(error.kind(), ConfigErrorKind::MissingSource { .. })),
        "{failed:?}"
    );
    assert_eq!(
        fixture.reloader.generation(),
        1,
        "a failure commits nothing"
    );
    assert_eq!(
        fixture.committed_hints(),
        [fixture.file("application.lines")],
        "the committed state keeps its own hints"
    );
    assert_eq!(
        fixture.reloader.watch_hints(),
        [
            fixture.file("application.lines"),
            fixture.file("missing.lines")
        ],
        "the missing include is watched, so creating it reloads"
    );
    assert_eq!(
        ReloadTarget::watch_hints(&fixture.reloader),
        fixture.reloader.watch_hints()
    );
}

#[test]
fn the_next_success_clears_a_failed_reload_s_hints_which_never_count_toward_it() {
    let fixture = Fixture::new("name = a\n");

    fixture.write("application.lines", "name = a\ninclude = missing.lines\n");
    fixture
        .reloader
        .reload()
        .expect_err("the missing include fails the reload");
    fixture.write("application.lines", "name = a\n");
    let staged = fixture.reloader.stage().expect("the revert stages");
    let empty = staged.is_empty();
    let summary = staged.commit().expect("the revert commits");

    assert!(empty, "the failed hints are not a change");
    assert_eq!(
        summary.generation, 0,
        "nothing changed, so nothing was committed"
    );
    assert_eq!(
        fixture.reloader.watch_hints(),
        [fixture.file("application.lines")],
        "the success cleared the failed hints"
    );
}

#[test]
fn a_binding_failure_keeps_the_run_s_hints() {
    let fixture = Fixture::new("port = 1\n");
    let port = fixture.reloader.bind::<Port>("").expect("the port binds");

    fixture.write("application.lines", "port = 1\ninclude = bad.lines\n");
    fixture.write("bad.lines", "port = high\n");
    let failed = fixture.reloader.reload();

    assert!(
        matches!(failed, Err(ReloadError::Bind { .. })),
        "{failed:?}"
    );
    assert_eq!(
        fixture.reloader.watch_hints(),
        [fixture.file("application.lines"), fixture.file("bad.lines")],
        "the file that broke the binding is watched until it is fixed"
    );
    assert_eq!(port.get().port, 1, "the failed reload published nothing");
}

#[test]
fn an_empty_reload_adopts_new_hints_and_keeps_the_generation() {
    let fixture = Fixture::new("name = a\n");

    fixture.extra.set("later.lines");
    let staged = fixture.reloader.stage().expect("the reload stages");
    let empty = staged.is_empty();
    let summary = staged.commit().expect("the reload commits");

    assert!(
        empty,
        "an absent optional file changes neither the tree nor the sources"
    );
    assert_eq!(summary.generation, 0);
    assert_eq!(
        fixture.committed_hints(),
        [
            fixture.file("application.lines"),
            fixture.file("later.lines")
        ],
        "the absent file is watched from now on"
    );
}
