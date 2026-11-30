//! How a [`ConfigManager`](super::ConfigManager) found its files, kept so that a reload repeats
//! the search instead of replaying the files it found: a profile file created after load is
//! read and an optional file deleted since is skipped, exactly as a fresh load would.

use std::path::{Path, PathBuf};

use tracing::{debug, trace};

use super::ConfigError;
use super::source::merge_into;
use crate::ConfigValue;
use crate::format::Formats;
use crate::sources::{File, Presence, Source};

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
    let mut discovered = Discovered::empty();

    discovered.merge(&File::by_extension(path, formats)?)?;

    for profile in profiles {
        let sibling = parent.join(format!("{stem}-{profile}.{extension}"));

        discovered.merge(&File::by_extension(sibling, formats)?.optional())?;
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
    fn merge_stem(&mut self, dir: &Path, stem: &str, formats: &Formats) -> Result<(), ConfigError> {
        for (extension, format) in formats.extensions() {
            self.merge(
                &File::with_format(dir.join(format!("{stem}.{extension}")), format).optional(),
            )?;
        }

        Ok(())
    }

    /// Reads `source` and merges it above everything read so far. An absent optional source
    /// is skipped; an absent required file fails as the read of a missing file.
    fn merge(&mut self, source: &File) -> Result<(), ConfigError> {
        let origin = source.origin();
        let path = origin.path().expect("a file has a path").to_path_buf();
        let Some(parsed) = source.read()? else {
            if source.presence() == Presence::Optional {
                trace!(target: "aquifer", %origin, "config file absent, skipping");

                return Ok(());
            }

            return Err(ConfigError::Io {
                path,
                source: std::io::ErrorKind::NotFound.into(),
            });
        };

        merge_into(&mut self.root, parsed);
        debug!(target: "aquifer", %origin, "merged config file");
        self.sources.push(path);

        Ok(())
    }
}
