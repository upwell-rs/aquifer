//! How a [`ConfigManager`](super::ConfigManager) found its files, kept so that a reload repeats
//! the search instead of replaying the files it found: a profile file created after load is
//! read and an optional file deleted since is skipped, exactly as a fresh load would.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tracing::{debug, trace};

use super::ConfigError;
use super::source::{Parser, merge_into};
use crate::ConfigValue;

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
    /// Reads the tree, choosing each file's parser from `parsers` by extension.
    pub(super) fn read(
        &self,
        parsers: &[(&'static str, Parser)],
    ) -> Result<Discovered, ConfigError> {
        match self {
            Self::Memory(root) => Ok(Discovered {
                root: root.clone(),
                sources: Vec::new(),
            }),
            Self::Directory { dir, profiles } => read_directory(dir, profiles, parsers),
            Self::File { path, profiles } => read_file(path, profiles, parsers),
        }
    }
}

fn read_directory(
    dir: &Path,
    profiles: &[String],
    parsers: &[(&'static str, Parser)],
) -> Result<Discovered, ConfigError> {
    let mut discovered = Discovered::empty();

    discovered.merge_stem(dir, "application", parsers)?;

    for profile in profiles {
        discovered.merge_stem(dir, &format!("application-{profile}"), parsers)?;
    }

    Ok(discovered)
}

fn read_file(
    path: &Path,
    profiles: &[String],
    parsers: &[(&'static str, Parser)],
) -> Result<Discovered, ConfigError> {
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
    let parser = parsers
        .iter()
        .find(|(candidate, _)| *candidate == extension)
        .map(|(_, parser)| *parser)
        .ok_or_else(unsupported)?;
    let mut discovered = Discovered::empty();

    discovered.merge(path.to_path_buf(), parser, Presence::Required)?;

    for profile in profiles {
        let sibling = parent.join(format!("{stem}-{profile}.{extension}"));

        discovered.merge(sibling, parser, Presence::Optional)?;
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

    /// Merges every present `stem.<ext>` file under `dir`, in parser order.
    fn merge_stem(
        &mut self,
        dir: &Path,
        stem: &str,
        parsers: &[(&'static str, Parser)],
    ) -> Result<(), ConfigError> {
        for (extension, parser) in parsers {
            self.merge(
                dir.join(format!("{stem}.{extension}")),
                *parser,
                Presence::Optional,
            )?;
        }

        Ok(())
    }

    /// Parses `path` and merges it above everything read so far. An optional file that does
    /// not exist is skipped; reading it rather than checking first means a file deleted
    /// between the check and the read is skipped too.
    fn merge(
        &mut self,
        path: PathBuf,
        parser: Parser,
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
        let parsed = match parser(&text) {
            Ok(parsed) => parsed,
            Err(source) => return Err(ConfigError::Parse { path, source }),
        };

        merge_into(&mut self.root, parsed);
        debug!(target: "aquifer", path = %path.display(), "merged config file");
        self.sources.push(path);

        Ok(())
    }
}
