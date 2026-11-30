//! `NotifyWatcher` and `Reloader::watch` against a real directory.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

use super::*;
use crate::trigger::testing::{Probe, ProbeTarget};

const DEBOUNCE: Duration = Duration::from_millis(100);

/// The burst test's debounce. The window opens at the first event and a later one never extends
/// it, so it must outlast the whole burst, which a loaded CI runner can stretch well past
/// `DEBOUNCE`.
const BURST_DEBOUNCE: Duration = Duration::from_secs(1);

/// How long a test waits to be sure that nothing more happens.
const QUIET: Duration = Duration::from_millis(600);

fn hint(path: &Path) -> WatchHint {
    WatchHint::File(path.to_path_buf())
}

/// A driver over `probe` that watches with `notify`.
fn watching(probe: &Arc<Probe>) -> DriverHandle {
    watching_with(probe, DEBOUNCE)
}

/// A driver over `probe` that watches with `notify`, debounced by `debounce`.
fn watching_with(probe: &Arc<Probe>, debounce: Duration) -> DriverHandle {
    ReloadDriver::new(ProbeTarget(Arc::clone(probe)))
        .debounce(debounce)
        .watcher(NotifyWatcher::new())
        .start()
        .expect("start the watcher")
}

/// Lets events from the test's own setup, which FSEvents may deliver after the watch is armed,
/// run their course, and returns how many reloads they caused.
fn settled(probe: &Probe) -> usize {
    std::thread::sleep(QUIET);

    probe.committed()
}

fn config_dir(probe: &Arc<Probe>) -> (TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("app.toml");

    fs::write(&file, "v = 0\n").expect("write the config");
    probe.set_hints(vec![hint(&file)]);

    (dir, file)
}

#[test]
fn an_edit_reloads() {
    let probe = Probe::new();
    let (_dir, file) = config_dir(&probe);
    let handle = watching(&probe);

    fs::write(&file, "v = 1\n").expect("edit the config");
    probe.wait_for_committed(1);
    handle.stop();

    assert_eq!(probe.causes(), [ReloadCause::FileWatch]);
}

#[test]
fn a_burst_of_writes_reloads_once() {
    let probe = Probe::new();
    let (_dir, file) = config_dir(&probe);
    let handle = watching_with(&probe, BURST_DEBOUNCE);
    let before = settled(&probe);

    for version in 0..50 {
        fs::write(&file, format!("v = {version}\n")).expect("edit the config");
    }

    probe.wait_for_committed(before + 1);
    std::thread::sleep(QUIET);
    handle.stop();

    assert_eq!(probe.committed(), before + 1);
}

#[test]
fn an_unrelated_file_in_the_same_directory_does_not_reload() {
    let probe = Probe::new();
    let (dir, file) = config_dir(&probe);
    let handle = watching(&probe);
    let before = settled(&probe);

    fs::write(dir.path().join(".app.toml.swp"), "swap").expect("write a neighbour");
    std::thread::sleep(QUIET);

    assert_eq!(
        probe.committed(),
        before,
        "a neighbour is not a config file"
    );

    fs::write(&file, "v = 1\n").expect("edit the config");
    probe.wait_for_committed(before + 1);
    handle.stop();
}

#[test]
fn a_directory_created_later_is_picked_up_and_re_armed_with_unchanged_hints() {
    let probe = Probe::new();
    let root = tempfile::tempdir().expect("temp dir");
    let conf = root.path().join("conf");
    let file = conf.join("app.toml");

    probe.set_hints(vec![hint(&file)]);

    let handle = watching(&probe);

    fs::create_dir_all(&conf).expect("create the directory");
    fs::write(&file, "v = 0\n").expect("write the config");
    probe.wait_for_committed(1);

    fs::write(&file, "v = 1\n").expect("edit the config");
    probe.wait_for_committed(2);
    handle.stop();
}

#[test]
fn an_entry_added_to_a_hinted_directory_reloads() {
    let probe = Probe::new();
    let root = tempfile::tempdir().expect("temp dir");
    let conf_d = root.path().join("conf.d");

    fs::create_dir_all(&conf_d).expect("create the directory");
    probe.set_hints(vec![WatchHint::Dir(conf_d.clone())]);

    let handle = watching(&probe);
    let before = settled(&probe);

    fs::write(conf_d.join("10-db.toml"), "v = 0\n").expect("add an entry");
    probe.wait_for_committed(before + 1);
    handle.stop();
}

#[test]
fn arming_before_starting_is_an_error() {
    let mut watcher = NotifyWatcher::new();

    let result = watcher.arm(&[]);

    assert!(matches!(result, Err(TriggerError::Other(_))));
}

#[test]
fn the_polling_backend_reloads_on_an_edit() {
    let probe = Probe::new();
    let (_dir, file) = config_dir(&probe);

    // The polling backend compares modification times in whole seconds.
    fs::File::options()
        .write(true)
        .open(&file)
        .and_then(|file| file.set_modified(SystemTime::now() - Duration::from_secs(3600)))
        .expect("age the config");

    let handle = ReloadDriver::new(ProbeTarget(Arc::clone(&probe)))
        .debounce(DEBOUNCE)
        .watcher(NotifyWatcher::poll(Duration::from_millis(50)))
        .start()
        .expect("start the polling watcher");

    fs::write(&file, "v = 1\n").expect("edit the config");
    probe.wait_for_committed(1);
    handle.stop();
}

#[cfg(feature = "toml")]
mod reloader {
    use serde::Deserialize;

    use super::*;
    use crate::{Config, ConfigManager, Toml};

    #[derive(Debug, Clone, PartialEq, Deserialize, Config)]
    struct Server {
        port: u16,
    }

    #[test]
    fn watching_a_reloader_updates_live_values_with_no_runtime() {
        let dir = tempfile::tempdir().expect("temp dir");

        fs::write(dir.path().join("application.toml"), "[server]\nport = 1\n").expect("write");

        let manager = ConfigManager::builder()
            .formats::<Toml>()
            .plan(crate::Files::new(dir.path(), "application"))
            .load()
            .expect("load");
        let reloader = Reloader::new(manager);
        let server = reloader.bind::<Server>("server").expect("bind");
        let handle = reloader.watch().expect("watch");

        fs::write(dir.path().join("application.toml"), "[server]\nport = 2\n").expect("edit");

        crate::trigger::testing::wait_until("the new port to be published", || {
            server.get().port == 2
        });
        handle.stop();
    }

    /// A [`NotifyWatcher`] that shares the hints it was last armed with, so a test can wait
    /// until the watch itself, not just the reloader, covers a file.
    #[cfg(feature = "profiles")]
    struct Armed(NotifyWatcher, Arc<std::sync::Mutex<Vec<WatchHint>>>);

    #[cfg(feature = "profiles")]
    impl Trigger for Armed {
        fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError> {
            self.0.start(requests)
        }

        fn stop(&mut self) {
            self.0.stop();
        }
    }

    #[cfg(feature = "profiles")]
    impl Watcher for Armed {
        fn arm(&mut self, hints: &[WatchHint]) -> Result<(), TriggerError> {
            let armed = self.0.arm(hints);

            *self.1.lock().expect("lock") = hints.to_vec();

            armed
        }
    }

    #[cfg(feature = "profiles")]
    #[test]
    fn creating_a_newly_included_file_reloads() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().join("application.toml");
        let redis = dir.path().join("application.redis.toml");
        let armed = Arc::new(std::sync::Mutex::new(Vec::new()));

        fs::write(&root, "[server]\nport = 1\n").expect("write");

        let pattern = crate::FilePattern::new("{base}.{name}").expect("the template is valid");
        let plan = crate::ProfilePlan::new(crate::Files::new(dir.path(), "application"), pattern)
            .includes("include");
        let reloader = Reloader::new(ConfigManager::load(plan).expect("load"));
        let server = reloader.bind::<Server>("server").expect("bind");
        let handle = ReloadDriver::new(reloader.clone())
            .watcher(Armed(NotifyWatcher::new(), Arc::clone(&armed)))
            .start()
            .expect("watch");

        fs::write(&root, "include = \"redis\"\n").expect("add an include");
        // The failed reload's hints reach the reloader before the driver re-arms the watcher
        // with them, and no follow-up reload covers that gap after a failure. Creating the file
        // inside it loses the event, so wait for the watcher, not the reloader.
        crate::trigger::testing::wait_until("the missing include to be watched", || {
            armed.lock().expect("lock").contains(&hint(&redis))
        });
        fs::write(&redis, "[server]\nport = 3\n").expect("create the include");

        crate::trigger::testing::wait_until("the included port to be published", || {
            server.get().port == 3
        });
        handle.stop();
    }
}
