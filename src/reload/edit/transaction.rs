//! Staging an edit: lock, find the target, read it, record the edit, write it with the file's
//! format, verify it, and stage the reload that reads it.

use std::path::Path;
use std::sync::Arc;

use super::atomic;
use super::lock::EditGuard;
use super::report::Written;
use super::staged::StagedEdit;
use crate::format::{ConfigFormats, EditSet, Edits, parse_by_id};
use crate::managed::ConfigManager;
use crate::reload::Reloader;
use crate::reload::StagedReload;
use crate::reload::state::State;
use crate::schema::ValueSchema;
use crate::sources::WriteTarget;
use crate::sources::write::{Candidate, ReadOverride, default_target};
use crate::write::{FileEdit, SecretPaths, WriteError, WriteErrorKind, same_tree};
use crate::{ConfigOverlay, ConfigValue};

/// Records `edit` on the write target at `path`, or the default target, and stages the reload
/// that reads the edited file. Nothing is written. The returned edit holds the edit lock.
pub(crate) fn stage<S, E, F>(
    reloader: &Reloader<S>,
    path: Option<&Path>,
    edit: F,
) -> Result<StagedEdit<S>, E>
where
    S: EditSet + ConfigFormats,
    E: From<WriteError>,
    F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>,
{
    let shared = &reloader.shared;
    let lock = shared.edit_lock.acquire();
    let state = shared.state.load_full();
    let target = target(&state.writable, path)?;
    let read = atomic::read(&target.path)?;
    let text = read.as_deref().unwrap_or_default();
    let tree = parse::<S>(&target, read.as_deref())?;
    let secrets = secret_paths(&shared.manager, &state);
    let mut file = FileEdit::new(&target, text, tree.clone(), &secrets, S::edit);

    edit(&mut file)?;

    let (edits, expected) = file.into_parts();
    let edited = if same_tree(&expected, &tree) {
        None
    } else {
        Some(edited::<S>(&target, text, &edits, &expected)?)
    };

    let recorded = Recorded {
        target,
        read,
        written: Written::of(&edits, &expected),
        edited,
        lock,
    };

    staged(reloader, recorded).map_err(E::from)
}

/// An edit recorded, written with its format and verified, ready to stage.
struct Recorded {
    target: WriteTarget,
    read: Option<String>,
    written: Written,
    /// The edited text and the tree it reads back as, or `None` when the edit leaves the
    /// file's tree as it was.
    edited: Option<(String, ConfigValue)>,
    lock: EditGuard,
}

/// Stages the reload that reads the `recorded` edit: the disk with the target read as the
/// edited tree, or the disk alone for an edit that changes nothing. A failure is the edit's
/// [`Rejected`](WriteErrorKind::Rejected).
fn staged<S: EditSet + ConfigFormats>(
    reloader: &Reloader<S>,
    recorded: Recorded,
) -> Result<StagedEdit<S>, WriteError> {
    let shared = Arc::clone(&reloader.shared);
    let overlay = ConfigOverlay::default();
    let Recorded {
        target,
        read,
        written,
        edited,
        lock,
    } = recorded;
    let (text, staged) = match edited {
        Some((text, tree)) => {
            let staged = ReadOverride::new(target.path.clone(), tree);

            (
                Some(text),
                StagedReload::prepare_overriding(shared, &overlay, staged),
            )
        }
        None => (None, StagedReload::prepare(shared, &overlay)),
    };
    let staged = staged.map_err(WriteErrorKind::Rejected)?;

    Ok(StagedEdit {
        reloader: reloader.clone(),
        target,
        read,
        text,
        written,
        staged,
        _lock: lock,
    })
}

/// The write target at `path` among `candidates`, or the default one without a path.
fn target(candidates: &[Candidate], path: Option<&Path>) -> Result<WriteTarget, WriteError> {
    let found = match path {
        None => default_target(candidates).ok_or(WriteErrorKind::NoWritableSource),
        Some(path) => candidates
            .iter()
            .map(|candidate| &candidate.target)
            .find(|target| target.path == path)
            .ok_or_else(|| WriteErrorKind::NotWritable {
                path: path.to_path_buf(),
            }),
    };

    Ok(found?.clone())
}

/// The file's own tree: `text` parsed with the target's format, or an empty table for an
/// absent file, which the edit creates.
fn parse<S: EditSet + ConfigFormats>(
    target: &WriteTarget,
    text: Option<&str>,
) -> Result<ConfigValue, WriteError> {
    let Some(text) = text else {
        return Ok(ConfigValue::Table(Vec::new()));
    };

    match parse_by_id::<S>(target.format, text) {
        Some(Ok(tree)) => Ok(tree),
        Some(Err(source)) => Err(WriteErrorKind::Parse {
            path: target.path.clone(),
            source: source.into(),
        }
        .into()),
        None => Err(not_in_set(target)),
    }
}

/// The secret paths of every type the reloader knows: the manager's registered bindings and
/// the reloader's live ones.
fn secret_paths<S>(manager: &ConfigManager<S>, state: &State) -> SecretPaths {
    let registered = manager
        .bindings()
        .iter()
        .map(|binding| (binding.path.as_str(), (binding.describe)()));
    let live = state
        .bindings
        .iter()
        .map(|bound| (bound.binding.path(), bound.binding.describe()));
    let schemas: Vec<(&str, ValueSchema)> = registered.chain(live).collect();

    SecretPaths::of(schemas.iter().map(|(path, schema)| (*path, schema)))
}

/// Applies `edits` to `text` with the target's format and verifies the result: parsed again
/// by the format that reads the file, it must be `expected`, or nothing is written
/// ([`Verify`](WriteErrorKind::Verify)). Returns the edited text and the tree it reads as.
fn edited<S: EditSet + ConfigFormats>(
    target: &WriteTarget,
    text: &str,
    edits: &Edits,
    expected: &ConfigValue,
) -> Result<(String, ConfigValue), WriteError> {
    let edited = S::edit(target.format, text, edits).ok_or_else(|| not_in_set(target))??;
    let read = parse_by_id::<S>(target.format, &edited)
        .and_then(Result::ok)
        .filter(|read| same_tree(read, expected));
    let Some(read) = read else {
        return Err(WriteErrorKind::Verify {
            target: target.clone(),
        }
        .into());
    };

    Ok((edited, read))
}

fn not_in_set(target: &WriteTarget) -> WriteError {
    WriteErrorKind::NotInSet {
        path: target.path.clone(),
        format: target.format,
    }
    .into()
}
