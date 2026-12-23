//! A recorded, verified and staged edit, and writing it.

use tracing::{debug, warn};

use super::atomic;
use super::lock::EditGuard;
use super::report::{WriteReport, Written};
use crate::format::{ConfigFormats, EditSet};
use crate::reload::{ReloadError, Reloader, StagedReload};
use crate::sources::WriteTarget;
use crate::write::{WriteError, WriteErrorKind};
use crate::{Enabled, ReloadSummary};

/// An edit that is recorded, verified and staged, but not yet written.
///
/// It holds the reloader's edit lock until it is committed, written or dropped, so every other
/// edit of the reloader waits for it; staging a second edit on the same thread while holding
/// one never returns.
#[must_use = "a staged edit writes nothing until it is committed or written"]
pub struct StagedEdit<S = Enabled> {
    pub(super) reloader: Reloader<S>,
    pub(super) target: WriteTarget,
    /// The file's text when the edit read it, `None` when it was absent.
    pub(super) read: Option<String>,
    /// The edited text, `None` when the edit leaves the file's settings as they were.
    pub(super) text: Option<String>,
    pub(super) written: Written,
    pub(super) staged: StagedReload<S>,
    pub(super) _lock: EditGuard,
}

impl<S: EditSet + ConfigFormats> StagedEdit<S> {
    /// The file it writes.
    pub fn target(&self) -> &WriteTarget {
        &self.target
    }

    /// The reload that committing publishes: its [`changed`](StagedReload::changed),
    /// [`value`](StagedReload::value) and [`get`](StagedReload::get) show the edited
    /// configuration.
    pub fn staged(&self) -> &StagedReload<S> {
        &self.staged
    }

    /// Writes the file atomically and commits the staged reload.
    ///
    /// Fails with [`Conflict`](WriteErrorKind::Conflict), writing nothing, when the file
    /// changed on disk since the edit read it; the edit is not run again. When another reload
    /// committed since the edit was staged, the configuration is reloaded from the disk, which
    /// now holds the edit, so the edit is still published; if that reload fails, the file is
    /// written but not published ([`Reload`](WriteErrorKind::Reload)).
    pub fn commit(self) -> Result<WriteReport, WriteError> {
        let Self {
            reloader,
            target,
            read,
            text,
            written,
            staged,
            _lock,
        } = self;
        let created = write(&target, read.as_deref(), text.as_deref())?;
        let reload = match text {
            Some(_) => publish(&reloader, &target, staged)?,
            None => ReloadSummary {
                generation: reloader.generation(),
                changed: 0,
            },
        };
        let shadowed = written.shadowed(&reloader.shared.state.load().root);
        let report = WriteReport {
            target,
            created,
            written: text.is_some(),
            reload,
            shadowed,
        };

        log(&report.target, created, report.written, reload.generation);

        Ok(report)
    }

    /// Writes the file atomically and drops the staged reload, for a framework whose own
    /// reload, run by its driver, picks the change up. Fails with
    /// [`Conflict`](WriteErrorKind::Conflict) like [`commit`](Self::commit).
    pub fn write(self) -> Result<WriteTarget, WriteError> {
        let created = write(&self.target, self.read.as_deref(), self.text.as_deref())?;

        log(
            &self.target,
            created,
            self.text.is_some(),
            self.reloader.generation(),
        );

        Ok(self.target)
    }
}

/// Writes `text` over the target, which must still hold `read`; nothing when there is no
/// text. Returns whether the file was created.
fn write(target: &WriteTarget, read: Option<&str>, text: Option<&str>) -> Result<bool, WriteError> {
    match text {
        Some(text) => atomic::replace(target, read, text),
        None => Ok(false),
    }
}

/// Commits `staged` once its file is written, or reloads from the disk when another reload
/// committed first.
fn publish<S: ConfigFormats>(
    reloader: &Reloader<S>,
    target: &WriteTarget,
    staged: StagedReload<S>,
) -> Result<ReloadSummary, WriteError> {
    let published = match staged.commit() {
        Err(ReloadError::Stale) => reloader.reload(),
        committed => committed,
    };

    published.map_err(|source| {
        warn!(
            target: "aquifer",
            path = %target.path.display(),
            format = %target.format,
            error = %source,
            "wrote the config file, but reloading it failed"
        );

        WriteErrorKind::Reload {
            target: target.clone(),
            source,
        }
        .into()
    })
}

/// The edit's one `debug` line. It names the file, never a value.
fn log(target: &WriteTarget, created: bool, written: bool, generation: u64) {
    debug!(
        target: "aquifer",
        path = %target.path.display(),
        format = %target.format,
        created,
        written,
        generation,
        "edited config file"
    );
}
