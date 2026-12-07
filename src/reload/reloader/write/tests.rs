//! The reloader's write targets: which writable file an edit defaults to, how reloads move
//! it, and the read override an edit is staged through.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use super::Reloader;
use crate::format::{Format, FormatSet};
use crate::managed::ConfigError;
use crate::reload::StagedReload;
use crate::sources::tests::{Lines, Pairs, table, write};
use crate::sources::write::ReadOverride;
use crate::sources::{Chain, File, Files, Flow, Plan, Requests, Round, WriteTarget};
use crate::{ConfigManager, ConfigOverlay};

/// The set every test here reads with: `.lines`, then `.pairs`.
type Both = (Lines, Pairs);

/// Requests an optional, writable `.lines` file for each name it holds, switched between
/// reloads without changing the tree.
#[derive(Clone)]
struct Named(PathBuf, Arc<Mutex<Vec<&'static str>>>);

impl<S: FormatSet> Plan<S> for Named {
    fn round(
        &mut self,
        _round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        for name in self.1.lock().expect("lock").iter() {
            requests.push(File::new(self.0.join(name), Lines).optional().writable());
        }

        Ok(Flow::Done)
    }
}

fn reloader(plan: impl Plan<Both>) -> Reloader<Both> {
    let manager = ConfigManager::builder()
        .formats::<Both>()
        .plan(plan)
        .load()
        .expect("the load succeeds");

    Reloader::new(manager)
}

fn target<F: Format>(dir: &Path, name: &str) -> WriteTarget {
    WriteTarget::new(dir.join(name), F::ID)
}

#[test]
fn a_writable_search_with_no_file_targets_the_first_extension() {
    let dir = TempDir::new().expect("create a temp dir");

    let reloader = reloader(Files::new(dir.path(), "config").writable());

    assert_eq!(
        reloader.write_target(),
        Some(target::<Lines>(dir.path(), "config.lines"))
    );
    assert_eq!(
        reloader.write_targets(),
        [
            target::<Lines>(dir.path(), "config.lines"),
            target::<Pairs>(dir.path(), "config.pairs")
        ]
    );
}

#[test]
fn the_later_of_two_present_files_is_the_target() {
    let dir = TempDir::new().expect("create a temp dir");

    write(dir.path(), "config.lines", "a = 1\n");
    write(dir.path(), "config.pairs", "b: 2\n");

    let reloader = reloader(Files::new(dir.path(), "config").writable());

    assert_eq!(
        reloader.write_target(),
        Some(target::<Pairs>(dir.path(), "config.pairs"))
    );
}

#[test]
fn an_unmarked_file_is_never_a_target() {
    let dir = TempDir::new().expect("create a temp dir");
    let shipped = write(dir.path(), "shipped.lines", "a = 1\n");
    let user = dir.path().join("user");

    let unmarked = reloader(Files::exact(&shipped));
    let mixed = reloader(Chain::new(
        Files::exact(&shipped),
        Files::new(&user, "config").writable(),
    ));

    assert_eq!(unmarked.write_target(), None);
    assert!(unmarked.write_targets().is_empty());
    assert_eq!(
        mixed.write_target(),
        Some(target::<Lines>(&user, "config.lines")),
        "the absent user file, not the present shipped one"
    );
    assert!(
        !mixed
            .write_targets()
            .iter()
            .any(|target| target.path == shipped)
    );
}

#[test]
fn a_reload_that_creates_or_deletes_a_file_moves_the_target() {
    let dir = TempDir::new().expect("create a temp dir");
    let reloader = reloader(Files::new(dir.path(), "config").writable());
    let loaded = reloader.write_target();

    let created = write(dir.path(), "config.pairs", "b: 2\n");
    reloader.reload().expect("the reload commits");
    let after_create = reloader.write_target();

    std::fs::remove_file(created).expect("delete the file");
    reloader.reload().expect("the reload commits");
    let after_delete = reloader.write_target();

    assert_eq!(loaded, Some(target::<Lines>(dir.path(), "config.lines")));
    assert_eq!(
        after_create,
        Some(target::<Pairs>(dir.path(), "config.pairs"))
    );
    assert_eq!(after_delete, loaded);
}

#[test]
fn a_reload_that_changes_only_the_targets_commits_them() {
    let dir = TempDir::new().expect("create a temp dir");
    let names = Arc::new(Mutex::new(vec!["a.lines"]));
    let reloader = reloader(Named(dir.path().to_path_buf(), Arc::clone(&names)));

    names.lock().expect("lock").push("b.lines");
    let summary = reloader.reload().expect("the reload commits");

    assert_eq!(summary.generation, 0, "nothing else changed");
    assert_eq!(
        reloader.write_targets(),
        [
            target::<Lines>(dir.path(), "a.lines"),
            target::<Lines>(dir.path(), "b.lines")
        ]
    );
}

#[test]
fn a_staged_read_override_reads_the_edit_instead_of_the_disk() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.lines", "name = disk\n");
    let reloader = reloader(Files::new(dir.path(), "config").writable());
    let staged = ReadOverride::new(&path, table(&[("name", "staged")]));

    let staged = StagedReload::prepare_overriding(
        Arc::clone(&reloader.shared),
        &ConfigOverlay::default(),
        staged,
    )
    .expect("the staged edit validates");

    assert_eq!(
        staged
            .get::<String>("name")
            .expect("the staged tree has it"),
        "staged"
    );
    assert_eq!(
        reloader
            .get::<String>("name")
            .expect("the committed tree has it"),
        "disk",
        "staging publishes nothing"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("read the file"),
        "name = disk\n"
    );
}

#[test]
fn a_committed_override_makes_a_created_file_the_target() {
    let dir = TempDir::new().expect("create a temp dir");
    let reloader = reloader(Files::new(dir.path(), "config").writable());
    let created = target::<Pairs>(dir.path(), "config.pairs");
    let staged = ReadOverride::new(&created.path, table(&[("name", "staged")]));

    StagedReload::prepare_overriding(
        Arc::clone(&reloader.shared),
        &ConfigOverlay::default(),
        staged,
    )
    .expect("the staged edit validates")
    .commit()
    .expect("the staged edit commits");

    assert_eq!(reloader.write_target(), Some(created));
    assert_eq!(
        reloader
            .get::<String>("name")
            .expect("the committed tree has it"),
        "staged"
    );
}
