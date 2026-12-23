//! Watching config files with `notify`, from its own event thread (the `watch` feature).
//!
//! [`NotifyWatcher`] is an ordinary [`Watcher`]: it works under any driver, including the
//! synchronous one, so [`Reloader::watch`] reloads on change with no async runtime.

mod filter;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use notify::{Config, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher as _};
use tracing::{debug, info, warn};

use self::filter::{Filter, watch_dirs};
use crate::{
    ConfigFormats, DriverHandle, ReloadCause, ReloadDriver, ReloadRequests, Reloader, Trigger,
    TriggerError, WatchHint, Watcher,
};

/// Which `notify` backend a [`NotifyWatcher`] uses.
#[derive(Clone, Copy, Debug)]
enum Backend {
    Native,
    Poll(Duration),
}

impl Backend {
    fn create(
        self,
        handler: impl FnMut(notify::Result<notify::Event>) + Send + 'static,
    ) -> notify::Result<Box<dyn notify::Watcher + Send>> {
        match self {
            Self::Native => {
                let backend = RecommendedWatcher::new(handler, Config::default())?;

                Ok(Box::new(backend))
            }

            Self::Poll(interval) => {
                let config = Config::default().with_poll_interval(interval);
                let backend = PollWatcher::new(handler, config)?;

                Ok(Box::new(backend))
            }
        }
    }
}

/// What `start` creates: the backend, the directories it watches and the filter its callback
/// shares.
struct Active {
    backend: Box<dyn notify::Watcher + Send>,
    dirs: HashSet<PathBuf>,
    filter: Arc<Mutex<Filter>>,
}

/// Watches the target's files with `notify` and requests a reload when one changes.
///
/// A `File` hint watches the file's directory, non-recursively, since editors replace files,
/// and a `Dir` hint watches the directory itself. When that directory does not exist yet, the
/// nearest ancestor that does exist is watched instead. An event requests a reload only if it
/// names a hinted file or an entry of a hinted directory, lies on the path to one that does not
/// exist yet, or names no path (a rescan); backend errors are logged and request a reload too,
/// since they usually mean dropped events.
pub struct NotifyWatcher {
    backend: Backend,
    active: Option<Active>,
}

impl NotifyWatcher {
    /// The platform's native backend (inotify, FSEvents, `ReadDirectoryChangesW`, kqueue).
    pub fn new() -> Self {
        Self {
            backend: Backend::Native,
            active: None,
        }
    }

    /// `notify`'s polling backend, for network file systems and some containers.
    pub fn poll(interval: Duration) -> Self {
        Self {
            backend: Backend::Poll(interval),
            active: None,
        }
    }
}

impl Default for NotifyWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Trigger for NotifyWatcher {
    fn start(&mut self, requests: ReloadRequests) -> Result<(), TriggerError> {
        let filter = Arc::new(Mutex::new(Filter::default()));
        let handler = handler(requests, Arc::clone(&filter));

        let backend = self.backend.create(handler).map_err(watch_error)?;

        self.active = Some(Active {
            backend,
            dirs: HashSet::new(),
            filter,
        });

        Ok(())
    }

    fn stop(&mut self) {
        self.active = None;
    }
}

impl Watcher for NotifyWatcher {
    fn arm(&mut self, hints: &[WatchHint]) -> Result<(), TriggerError> {
        let Some(active) = self.active.as_mut() else {
            return Err(TriggerError::Other("the watcher is not started".into()));
        };

        *lock(&active.filter) = Filter::new(hints);

        let wanted = watch_dirs(hints);
        let mut failure = None;

        for dir in active.dirs.difference(&wanted).cloned().collect::<Vec<_>>() {
            if let Err(error) = active.backend.unwatch(&dir) {
                debug!(target: "aquifer", %error, "failed to stop watching a config directory");
            }

            active.dirs.remove(&dir);
        }

        for dir in wanted.difference(&active.dirs.clone()) {
            match active.backend.watch(dir, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    active.dirs.insert(dir.clone());
                }

                Err(error) => failure = failure.or(Some(error)),
            }
        }

        info!(
            target: "aquifer",
            watched = active.dirs.len(),
            "watching config files for changes"
        );

        failure.map_or(Ok(()), |error| Err(watch_error(error)))
    }
}

fn handler(
    requests: ReloadRequests,
    filter: Arc<Mutex<Filter>>,
) -> impl FnMut(notify::Result<notify::Event>) + Send + 'static {
    move |result| match result {
        Ok(event) => {
            let filter = lock(&filter);

            if filter.matches(&event) {
                requests.request(ReloadCause::FileWatch);

                if filter.hits_ancestor(&event) {
                    requests.rearm();
                }
            }
        }

        Err(error) => {
            warn!(target: "aquifer", %error, "the config file watcher reported an error");
            requests.request(ReloadCause::FileWatch);
        }
    }
}

fn watch_error(error: notify::Error) -> TriggerError {
    TriggerError::Watch(Box::new(error))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<S: ConfigFormats> Reloader<S> {
    /// Watches the reloader's [`watch_hints`](Self::watch_hints) and reloads on change, on a
    /// background thread with no async runtime:
    /// `ReloadDriver::new(self.clone()).watcher(NotifyWatcher::new()).start()`. Dropping the
    /// handle stops watching.
    pub fn watch(&self) -> Result<DriverHandle, TriggerError> {
        ReloadDriver::new(self.clone())
            .watcher(NotifyWatcher::new())
            .start()
    }
}

#[cfg(test)]
mod tests;
