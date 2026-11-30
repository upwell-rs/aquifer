//! How a [`ConfigManager`](super::ConfigManager) found its files, kept so that a reload repeats
//! the search instead of replaying the files it found: a profile file created after load is
//! read and an optional file deleted since is skipped, exactly as a fresh load would.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tracing::{debug, trace};

use super::ConfigError;
use super::source::merge_into;
use crate::ConfigValue;
use crate::format::FormatSet;

/// How a manager's tree is read. A reload runs it again with the profile selection frozen at
/// load.
#[derive(Clone)]
pub(super) enum Discovery {
    /// A document parsed in memory (or none, for an empty manager); a reload keeps it.
    Memory(ConfigValue),
    /// `application`, then each `application-<profile>` stem in `dir`. Every file is optional.
    Directory { dir: PathBuf, profiles: Vec<String> },
    /// One required file, then its optional `<stem>-<profile>.<ext>` siblings.
    File {
        path: PathBuf,
        profiles: Vec<String>,
    },
}

/// A tree read by a [`Discovery`] and the files it was read from, in merge order.
pub(crate) struct Discovered {
    pub(crate) root: ConfigValue,
    pub(crate) sources: Vec<PathBuf>,
}

/// Whether a missing file fails the read or is skipped.
#[derive(Clone, Copy)]
enum Presence {
    Required,
    Optional,
}

impl Discovery {
    /// Reads the tree, choosing each file's format from the set `S` by extension.
    pub(super) fn read<S: FormatSet>(&self) -> Result<Discovered, ConfigError> {
        match self {
            Self::Memory(root) => Ok(Discovered {
                root: root.clone(),
                sources: Vec::new(),
            }),
            Self::Directory { dir, profiles } => read_directory::<S>(dir, profiles),
            Self::File { path, profiles } => read_file::<S>(path, profiles),
        }
    }
}

fn read_directory<S: FormatSet>(
    dir: &Path,
    profiles: &[String],
) -> Result<Discovered, ConfigError> {
    let mut discovered = Discovered::empty();

    discovered.merge_stem::<S>(dir, "application")?;

    for profile in profiles {
        discovered.merge_stem::<S>(dir, &format!("application-{profile}"))?;
    }

    Ok(discovered)
}

fn read_file<S: FormatSet>(path: &Path, profiles: &[String]) -> Result<Discovered, ConfigError> {
    let unsupported = || ConfigError::UnsupportedFormat {
        path: path.to_path_buf(),
    };
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(unsupported)?;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or_else(unsupported)?;

    if !S::claims(extension) {
        return Err(unsupported());
    }

    let mut discovered = Discovered::empty();

    discovered.merge::<S>(path.to_path_buf(), extension, Presence::Required)?;

    for profile in profiles {
        let sibling = parent.join(format!("{stem}-{profile}.{extension}"));

        discovered.merge::<S>(sibling, extension, Presence::Optional)?;
    }

    Ok(discovered)
}

impl Discovered {
    fn empty() -> Self {
        Self {
            root: ConfigValue::Table(Vec::new()),
            sources: Vec::new(),
        }
    }

    /// Merges every present `stem.<ext>` file under `dir`, in search order.
    fn merge_stem<S: FormatSet>(&mut self, dir: &Path, stem: &str) -> Result<(), ConfigError> {
        for extension in S::extensions() {
            self.merge::<S>(
                dir.join(format!("{stem}.{extension}")),
                extension,
                Presence::Optional,
            )?;
        }

        Ok(())
    }

    /// Parses `path` with the format of `S` that claims `extension` and merges it above
    /// everything read so far. An optional file that does not exist is skipped; reading it
    /// rather than checking first means a file deleted between the check and the read is
    /// skipped too.
    fn merge<S: FormatSet>(
        &mut self,
        path: PathBuf,
        extension: &str,
        presence: Presence,
    ) -> Result<(), ConfigError> {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,

            Err(error)
                if error.kind() == ErrorKind::NotFound
                    && matches!(presence, Presence::Optional) =>
            {
                trace!(target: "aquifer", path = %path.display(), "config file absent, skipping");

                return Ok(());
            }

            Err(source) => return Err(ConfigError::Io { path, source }),
        };
        let parsed = match S::parse_by_extension(extension, &text) {
            Some(Ok(parsed)) => parsed,
            Some(Err(source)) => return Err(ConfigError::Parse { path, source }),
            None => return Err(ConfigError::UnsupportedFormat { path }),
        };

        merge_into(&mut self.root, parsed);
        debug!(target: "aquifer", path = %path.display(), "merged config file");
        self.sources.push(path);

        Ok(())
    }
}
