//! Applying recorded edits to a file's text with the format that writes the file.

use super::{WriteError, WriteErrorKind};
use crate::TemplateErrorKind;
use crate::format::{EditSet, Edits, FormatError, FormatErrorKind, Key};
use crate::sources::WriteTarget;

/// [`apply`] with one set, as a plain function: how the edit recorder reaches the format that
/// edits its file, without naming the set.
pub(crate) type EditFn = fn(&WriteTarget, &str, &Edits) -> Result<String, WriteError>;

/// Applies `edits` to `text`, the text of `target`, with the format of `S` that writes it.
///
/// Fails with [`NotInSet`](WriteErrorKind::NotInSet) when `S` has no such format, and otherwise
/// with the editor's error, without the source an editor may have kept, which can quote the file.
pub(crate) fn apply<S: EditSet>(
    target: &WriteTarget,
    text: &str,
    edits: &Edits,
) -> Result<String, WriteError> {
    let Some(index) = S::find_writer(Key::Id(target.format.as_str())) else {
        return Err(not_in_set(target));
    };

    S::edit(index, text, edits).map_err(|error| refused(target, error.without_source()).into())
}

/// No format of the set has the id of `target`'s.
pub(crate) fn not_in_set(target: &WriteTarget) -> WriteError {
    WriteErrorKind::NotInSet {
        path: target.path.clone(),
        format: target.format,
    }
    .into()
}

/// Why the editor failed with `error`. A syntax error with no key path is the file's own, met
/// when the editor opened it, so it names the file.
fn refused(target: &WriteTarget, error: FormatError) -> WriteErrorKind {
    if error.kind() == FormatErrorKind::Syntax && error.path().is_none() {
        return WriteErrorKind::Parse {
            path: target.path.clone(),
            source: TemplateErrorKind::Syntax(error).into(),
        };
    }

    WriteErrorKind::Edit(error)
}

#[cfg(test)]
mod tests;
