//! Readable pieces of configuration that carry their own parser: files and in-memory
//! documents.

use std::borrow::Cow;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::origin::{Origin, Presence};
use crate::ConfigValue;
use crate::format::{AnyFormat, Formats};
use crate::managed::ConfigError;

/// The label of an in-memory document.
pub(crate) const IN_MEMORY: &str = "<in-memory>";

/// One readable piece of configuration that carries its own parser.
pub(crate) trait Source: Send + Sync + 'static {
    /// Where it comes from.
    fn origin(&self) -> &Origin;

    /// Reads and parses it. `Ok(None)` means the item is absent (a file that does not exist);
    /// the engine then applies [`presence`](Self::presence). Any other failure is an error.
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError>;

    /// Whether absence fails the load.
    fn presence(&self) -> Presence {
        Presence::Required
    }
}

/// A file read with one format.
#[derive(Clone, Debug)]
pub(crate) struct File {
    origin: Origin,
    format: AnyFormat,
    presence: Presence,
}

impl File {
    /// A required file parsed with `format`.
    pub(crate) fn with_format(path: impl Into<PathBuf>, format: AnyFormat) -> Self {
        Self {
            origin: Origin::File(path.into()),
            format,
            presence: Presence::Required,
        }
    }

    /// A required file whose format `formats` picks by extension. Fails with
    /// [`ConfigError::UnsupportedFormat`] when the path has no extension or no format claims
    /// it.
    pub(crate) fn by_extension(
        path: impl Into<PathBuf>,
        formats: &Formats,
    ) -> Result<Self, ConfigError> {
        let path = path.into();
        let format = path
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(|extension| formats.for_extension(extension));

        match format {
            Some(format) => Ok(Self::with_format(path, format)),
            None => Err(ConfigError::UnsupportedFormat { path }),
        }
    }

    /// This file, skipped when absent.
    pub(crate) fn optional(self) -> Self {
        Self {
            presence: Presence::Optional,
            ..self
        }
    }

    fn path(&self) -> &Path {
        self.origin.path().expect("a file's origin is its path")
    }
}

impl Source for File {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    /// Reads the file directly rather than checking that it exists first, so a file deleted
    /// between a check and the read is absent too.
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        let path = self.path();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(ConfigError::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };

        parse(self.format, &text, path).map(Some)
    }

    fn presence(&self) -> Presence {
        self.presence
    }
}

/// An in-memory document, parsed at each read, so a reload keeps it.
#[derive(Clone, Debug)]
pub(crate) struct Memory {
    origin: Origin,
    format: AnyFormat,
    text: Arc<str>,
}

impl Memory {
    /// The document `text`, parsed with `format` and labelled `<in-memory>`.
    pub(crate) fn with_format(format: AnyFormat, text: impl Into<Arc<str>>) -> Self {
        Self {
            origin: Origin::Memory(Cow::Borrowed(IN_MEMORY)),
            format,
            text: text.into(),
        }
    }
}

impl Source for Memory {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        let label = self.origin.to_string();

        parse(self.format, &self.text, Path::new(&label)).map(Some)
    }
}

/// Parses `text` with `format`, reporting a failure at `path`.
fn parse(format: AnyFormat, text: &str, path: &Path) -> Result<ConfigValue, ConfigError> {
    format.parse(text).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })
}
