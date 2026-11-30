use std::fs;
use std::path::Path;

use notify::event::{AccessKind, AccessMode, CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::{Event, EventKind};

use super::*;

fn event(kind: EventKind, path: &Path) -> Event {
    Event::new(kind).add_path(path.to_path_buf())
}

fn modified(path: &Path) -> Event {
    event(EventKind::Modify(ModifyKind::Any), path)
}

fn hint(path: &Path) -> WatchHint {
    WatchHint::File(path.to_path_buf())
}

#[test]
fn a_hinted_file_matches_and_a_neighbour_does_not() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("app.toml");
    let filter = Filter::new(&[hint(&file)]);

    assert!(filter.matches(&modified(&file)));
    assert!(!filter.matches(&modified(&dir.path().join(".app.toml.swp"))));
}

#[test]
fn a_directory_on_the_way_to_a_missing_file_matches() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("conf").join("app.toml");
    let filter = Filter::new(&[hint(&file)]);

    assert!(filter.matches(&event(
        EventKind::Create(CreateKind::Folder),
        &dir.path().join("conf")
    )));
    assert!(!filter.matches(&modified(&dir.path().join("other"))));
}

#[test]
fn an_event_on_the_existing_directory_of_a_hinted_file_does_not_match() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("app.toml");
    let filter = Filter::new(&[hint(&file)]);

    // FSEvents also reports the directory itself when a neighbour is written next to the file.
    assert!(!filter.matches(&modified(dir.path())));
    assert!(!filter.hits_ancestor(&modified(dir.path())));
}

#[test]
fn removing_or_moving_the_existing_directory_of_a_hinted_file_matches() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("app.toml");
    let filter = Filter::new(&[hint(&file)]);

    let removed = event(EventKind::Remove(RemoveKind::Folder), dir.path());
    let moved = event(
        EventKind::Modify(ModifyKind::Name(RenameMode::From)),
        dir.path(),
    );

    assert!(filter.matches(&removed) && filter.hits_ancestor(&removed));
    assert!(filter.matches(&moved) && filter.hits_ancestor(&moved));
}

#[test]
fn an_event_without_a_path_is_a_rescan_and_matches() {
    let filter = Filter::new(&[]);

    assert!(filter.matches(&Event::new(EventKind::Other)));
}

#[test]
fn reading_a_file_is_not_a_change_but_closing_it_after_a_write_is() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("app.toml");
    let filter = Filter::new(&[hint(&file)]);

    let read = event(EventKind::Access(AccessKind::Read), &file);
    let written = event(
        EventKind::Access(AccessKind::Close(AccessMode::Write)),
        &file,
    );

    assert!(!filter.matches(&read));
    assert!(filter.matches(&written));
}

#[test]
fn a_file_is_watched_through_its_directory() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("app.toml");

    let dirs = watch_dirs(&[hint(&file)]);

    assert_eq!(dirs, HashSet::from([dir.path().to_path_buf()]));
}

#[test]
fn a_missing_directory_falls_back_to_its_nearest_existing_ancestor() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("a").join("b").join("app.toml");

    let dirs = watch_dirs(&[hint(&file)]);

    assert_eq!(dirs, HashSet::from([dir.path().to_path_buf()]));

    fs::create_dir_all(dir.path().join("a")).expect("create a");

    assert_eq!(
        watch_dirs(&[hint(&file)]),
        HashSet::from([dir.path().join("a")])
    );
}
