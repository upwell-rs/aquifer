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
use crate::sources::write::{Candidate, ReadOverride, default_candidate};
use crate::write::{
    FileEdit, SecretPaths, WriteError, WriteErrorKind, apply, not_in_set, same_tree,
};
use crate::{ConfigOverlay, ConfigValue, ParseError};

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
    let candidate = candidate(&state.writable, path)?;
    let target = &candidate.target;
    let read = atomic::read(&target.path)?;
    let text = read.as_deref().unwrap_or_default();
    let tree = parse::<S>(candidate, read.as_deref())?;
    let secrets = secret_paths(&shared.manager, &state);
    let mut file = FileEdit::new(target, text, tree.clone(), &secrets, apply::<S>);

    edit(&mut file)?;

    let (edits, expected) = file.into_parts();
    let edited = if same_tree(&expected, &tree) {
        None
    } else {
        Some(edited::<S>(candidate, text, &edits, &expected)?)
    };

    let recorded = Recorded {
        target: target.clone(),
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

/// The candidate at `path` among `candidates`, or the default one without a path.
fn candidate<'c>(
    candidates: &'c [Candidate],
    path: Option<&Path>,
) -> Result<&'c Candidate, WriteError> {
    let found = match path {
        None => default_candidate(candidates).ok_or(WriteErrorKind::NoWritableSource),
        Some(path) => candidates
            .iter()
            .find(|candidate| candidate.target.path == path)
            .ok_or_else(|| WriteErrorKind::NotWritable {
                path: path.to_path_buf(),
            }),
    };

    Ok(found?)
}

/// The file's own tree: `text` read as the file is loaded, or an empty table for an
/// absent file, which the edit creates. A file that reads as null, such as an empty YAML file,
/// is an empty table too: its editor takes it as a new document, and refuses to set a key in one
/// that spells out `null`.
fn parse<S: EditSet + ConfigFormats>(
    candidate: &Candidate,
    text: Option<&str>,
) -> Result<ConfigValue, WriteError> {
    let Some(text) = text else {
        return Ok(ConfigValue::Table(Vec::new()));
    };

    match read_as::<S>(candidate, text) {
        Some(Ok(ConfigValue::Null)) => Ok(ConfigValue::Table(Vec::new())),
        Some(Ok(tree)) => Ok(tree),
        Some(Err(source)) => Err(WriteErrorKind::Parse {
            path: candidate.target.path.clone(),
            source: source.into(),
        }
        .into()),
        None => Err(not_in_set(&candidate.target)),
    }
}

/// `text` parsed with the format the candidate's source reads the file with, so a `.json` file
/// that `Json5` loads is edited with its comments. When only the source's own set holds that
/// format, the one that writes the file reads it. `None` when `S` has neither.
fn read_as<S: ConfigFormats>(
    candidate: &Candidate,
    text: &str,
) -> Option<Result<ConfigValue, ParseError>> {
    parse_by_id::<S>(candidate.reader, text)
        .or_else(|| parse_by_id::<S>(candidate.target.format, text))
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
/// as the file is loaded, it must be `expected`, or nothing is written
/// ([`Verify`](WriteErrorKind::Verify)). Returns the edited text and the tree it reads as.
fn edited<S: EditSet + ConfigFormats>(
    candidate: &Candidate,
    text: &str,
    edits: &Edits,
    expected: &ConfigValue,
) -> Result<(String, ConfigValue), WriteError> {
    let edited = apply::<S>(&candidate.target, text, edits)?;
    let read = read_as::<S>(candidate, &edited)
        .and_then(Result::ok)
        .filter(|read| same_tree(read, expected));
    let Some(read) = read else {
        return Err(WriteErrorKind::Verify {
            target: candidate.target.clone(),
        }
        .into());
    };

    Ok((edited, read))
}
