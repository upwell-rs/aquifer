//! `NotifyWatcher` and `Reloader::watch` against a real directory.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

use super::*;
use crate::trigger::testing::{Probe, ProbeTarget};

const DEBOUNCE: Duration = Duration::from_millis(100);

/// How long a test waits to be sure that nothing more happens.
const QUIET: Duration = Duration::from_millis(600);

fn hint(path: &Path) -> WatchHint {
    WatchHint::File(path.to_path_buf())
}

/// A driver over `probe` that watches with `notify`.
fn watching(probe: &Arc<Probe>) -> DriverHandle {
    ReloadDriver::new(ProbeTarget(Arc::clone(probe)))
        .debounce(DEBOUNCE)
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

/// The burst lands while a reload is held open, so all its events merge into one pending reload
/// however long the writes take: under write-back pressure each write can block for 100 ms or
/// more, which spreads a burst over several debounce windows (#54). The debounce itself is pinned
/// by the drivers' `a_burst_of_requests_runs_one_reload`.
#[test]
fn a_burst_of_writes_reloads_once() {
    let probe = Probe::new();
    let (_dir, file) = config_dir(&probe);
    let handle = watching(&probe);
    let before = settled(&probe);

    probe.close_gate();
    handle.requests().request(ReloadCause::Requested);
    probe.wait_for_attempts(before + 1);

    for version in 0..50 {
        fs::write(&file, format!("v = {version}\n")).expect("edit the config");
    }

    std::thread::sleep(QUIET);
    probe.open_gate();
    probe.wait_for_committed(before + 2);
    std::thread::sleep(QUIET);
    handle.stop();

    assert_eq!(
        probe.causes()[before..],
        [ReloadCause::Requested, ReloadCause::FileWatch]
    );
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

    /// How long [`SlowArm`] takes to arm: far longer than the driver needs to get from a
    /// failed reload to the re-arm, so a file the test creates at once lands in that gap.
    #[cfg(feature = "profiles")]
    const ARM_DELAY: Duration = Duration::from_millis(200);

    /// A [`NotifyWatcher`] that takes [`ARM_DELAY`] to arm.
    #[cfg(feature = "profiles")]
    struct SlowArm(NotifyWatcher);

    #[cfg(feature = "profiles")]
    impl Trigger for SlowArm {
        fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError> {
            self.0.start(requests)
        }

        fn stop(&mut self) {
            self.0.stop();
        }
    }

    #[cfg(feature = "profiles")]
    impl Watcher for SlowArm {
        fn arm(&mut self, hints: &[WatchHint]) -> Result<(), TriggerError> {
            std::thread::sleep(ARM_DELAY);

            self.0.arm(hints)
        }
    }

    /// A reload fails because an added include has no file yet, and the file appears before
    /// the watcher holds its hint. The event is lost; the follow-up reload after the re-arm
    /// reads the file.
    #[cfg(feature = "profiles")]
    #[test]
    fn a_newly_included_file_created_before_the_watcher_re_arms_reloads() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().join("application.toml");
        let redis = dir.path().join("application.redis.toml");

        fs::write(&root, "[server]\nport = 1\n").expect("write");

        let pattern = crate::FilePattern::new("{base}.{name}").expect("the template is valid");
        let plan = crate::ProfilePlan::new(crate::Files::new(dir.path(), "application"), pattern)
            .includes("include");
        let reloader = Reloader::new(ConfigManager::load(plan).expect("load"));
        let server = reloader.bind::<Server>("server").expect("bind");
        let handle = ReloadDriver::new(reloader.clone())
            .watcher(SlowArm(NotifyWatcher::new()))
            .start()
            .expect("watch");

        fs::write(&root, "include = \"redis\"\n").expect("add an include");
        crate::trigger::testing::wait_until("the reload to fail on the missing include", || {
            reloader.watch_hints().contains(&hint(&redis))
        });
        fs::write(&redis, "[server]\nport = 3\n").expect("create the include");

        crate::trigger::testing::wait_until("the included port to be published", || {
            server.get().port == 3
        });
        handle.stop();
    }
}
