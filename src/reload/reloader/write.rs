//! The files a reloader may write changed settings back to (aquifer#65).

use super::Reloader;
use crate::format::FormatSet;
use crate::sources::WriteTarget;
use crate::sources::write::{default_target, targets};

impl<S: FormatSet> Reloader<S> {
    /// Where an edit without a path writes: the writable file with the highest precedence
    /// that is present, else the first writable file the plan requested. `None` when the
    /// committed run layered no writable file.
    ///
    /// It follows the commits: a reload that creates or deletes a writable file moves it. For
    /// a writable [`Files::new(dir, "config")`](crate::Files::new) search with no file yet, it
    /// is `config.<first extension of the set>`, such as `config.toml`.
    pub fn write_target(&self) -> Option<WriteTarget> {
        default_target(&self.shared.state.load().writable).cloned()
    }

    /// Every writable file of the committed run, present or not, each once, in merge order:
    /// each [`File::writable`](crate::sources::File::writable) and every file a
    /// [`Files::writable`](crate::Files::writable) search tried.
    pub fn write_targets(&self) -> Vec<WriteTarget> {
        targets(&self.shared.state.load().writable)
    }
}

#[cfg(test)]
mod tests;
