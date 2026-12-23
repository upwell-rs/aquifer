//! Writing changed settings back to the config files a reloader reads (aquifer#65): which files
//! may be written, and the edits that write them.

use std::path::Path;

use serde::Serialize;

use super::Reloader;
use crate::ConfigPath;
use crate::format::{ConfigFormats, EditSet};
use crate::reload::edit::{self, StagedEdit, WriteReport};
use crate::sources::WriteTarget;
use crate::sources::write::{default_candidate, targets};
use crate::write::{FileEdit, WriteError};

impl<S: EditSet + ConfigFormats> Reloader<S> {
    /// Where an edit without a path writes: the writable file with the highest precedence
    /// that is present, else the first writable file the plan requested. `None` when the
    /// committed run layered no writable file.
    ///
    /// It follows the commits: a reload that creates or deletes a writable file moves it. For
    /// a writable [`Files::new(dir, "config")`](crate::Files::new) search with no file yet, it
    /// is `config.<first extension of the set>`, such as `config.toml`.
    pub fn write_target(&self) -> Option<WriteTarget> {
        default_candidate(&self.shared.state.load().writable)
            .map(|candidate| candidate.target.clone())
    }

    /// Every writable file of the committed run, present or not, each once, in merge order:
    /// each [`File::writable`](crate::sources::File::writable) and every file a
    /// [`Files::writable`](crate::Files::writable) search tried.
    pub fn write_targets(&self) -> Vec<WriteTarget> {
        targets(&self.shared.state.load().writable)
    }

    /// Edits the [default write target](Self::write_target), then commits the reload that
    /// reads it, so every [`Live`](crate::Live) handle shows the edit before this returns.
    ///
    /// `edit` runs exactly once, on a [`FileEdit`] of the file alone: it sees none of the
    /// other layers, and nothing from them is copied into the file. It is
    /// [`stage_edit(None, edit)`](Self::stage_edit) followed by [`StagedEdit::commit`]:
    ///
    /// 1. The edit lock is taken, so the edits of this reloader and its clones run one at a
    ///    time. Reads, binds and reloads take no lock.
    /// 2. The file is read; an absent file is an empty document, created by the edit.
    /// 3. `edit` records its changes, each checked as it is made (see [`FileEdit`]). A
    ///    [`Secret`](crate::Secret) field is known only when a bound or registered type
    ///    declares it through `#[derive(Config)]`.
    /// 4. The file's format writes the changes, keeping what it can of the file's layout, and
    ///    the result must read back as the edit ([`Verify`](crate::WriteErrorKind::Verify)).
    /// 5. The reload that reads the edited file is staged and validated like any reload, so
    ///    an edit a bound type rejects fails with
    ///    [`Rejected`](crate::WriteErrorKind::Rejected), and nothing is written.
    /// 6. The file must still hold what step 2 read
    ///    ([`Conflict`](crate::WriteErrorKind::Conflict) otherwise), and is replaced
    ///    atomically by renaming a temporary file over it.
    ///
    /// An edit that leaves the file's settings as they were writes and reloads nothing. The
    /// report lists the set leaves that a layer above the file, such as an environment
    /// variable, still overrides.
    ///
    /// A hand edit of the file between the content check and the rename is lost; editors do
    /// not honour file locks, so the window is kept to one compare and one rename instead.
    /// Calling an edit method from inside `edit`, or while holding a [`StagedEdit`] on the
    /// same thread, never returns.
    pub fn edit_file<E, F>(&self, edit: F) -> Result<WriteReport, E>
    where
        E: From<WriteError>,
        F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>,
    {
        Ok(self.stage_edit(None, edit)?.commit()?)
    }

    /// Like [`edit_file`](Self::edit_file), on the write target at `path`, as the plan names
    /// it: one of [`write_targets`](Self::write_targets), else
    /// [`NotWritable`](crate::WriteErrorKind::NotWritable).
    pub fn edit_file_at<E, F>(&self, path: &Path, edit: F) -> Result<WriteReport, E>
    where
        E: From<WriteError>,
        F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>,
    {
        Ok(self.stage_edit(Some(path), edit)?.commit()?)
    }

    /// Records, verifies and stages an edit without writing it: `target` is a write target's
    /// path, or `None` for the [default](Self::write_target). Commit it with
    /// [`StagedEdit::commit`], or write it without publishing with [`StagedEdit::write`].
    ///
    /// The staged edit holds the edit lock until it is committed, written or dropped.
    pub fn stage_edit<E, F>(&self, target: Option<&Path>, edit: F) -> Result<StagedEdit<S>, E>
    where
        E: From<WriteError>,
        F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>,
    {
        edit::stage(self, target, edit)
    }

    /// Writes `value` to the default write target at [`T::PATH`](ConfigPath::PATH): only the
    /// leaves that differ from the committed `T`, read as [`ConfigManager::get_config`] reads
    /// it, so a value from the environment, a default or a resolved placeholder is never
    /// copied into the file, and an unchanged `${…}` template stays.
    ///
    /// A key `value` no longer has, or that is now `None`, is removed from the file. A
    /// [`Secret`](crate::Secret) field has no `Serialize` impl, so a type holding one marks it
    /// `#[serde(skip_serializing)]`, and it is never written. A changed leaf that the file
    /// holds as a template fails with [`Templated`](crate::WriteErrorKind::Templated).
    ///
    /// [`ConfigManager::get_config`]: crate::ConfigManager::get_config
    pub fn write_section<T: ConfigPath + Serialize>(
        &self,
        value: &T,
    ) -> Result<WriteReport, WriteError> {
        let value = edit::serialized(value)?;

        self.edit_file(|file| {
            let committed = edit::committed::<S, T>(self);

            edit::record_changes(file, T::PATH, committed.as_ref(), &value)
        })
    }
}

#[cfg(test)]
mod tests;
