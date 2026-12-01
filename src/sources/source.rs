//! Readable pieces of configuration that carry their own parser: files and in-memory
//! documents.

use std::borrow::Cow;
use std::fmt;
use std::io::ErrorKind;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::origin::{Origin, Presence};
use crate::format::FormatSet;
use crate::managed::ConfigError;
use crate::{ConfigValue, TemplateError};

/// The label of an in-memory document.
const IN_MEMORY: &str = "<in-memory>";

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

/// A file whose format the set `S` picks by its extension, statically.
pub(crate) struct File<S> {
    origin: Origin,
    presence: Presence,
    formats: PhantomData<fn() -> S>,
}

impl<S: FormatSet> File<S> {
    /// A required file whose format `S` picks by extension. Fails with
    /// [`ConfigError::UnsupportedFormat`] when the path has no extension or no format of `S`
    /// claims it.
    pub(crate) fn by_extension(path: impl Into<PathBuf>) -> Result<Self, ConfigError> {
        let path = path.into();

        if !extension(&path).is_some_and(S::claims) {
            return Err(ConfigError::UnsupportedFormat { path });
        }

        Ok(Self {
            origin: Origin::File(path),
            presence: Presence::Required,
            formats: PhantomData,
        })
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

impl<S> Clone for File<S> {
    fn clone(&self) -> Self {
        Self {
            origin: self.origin.clone(),
            presence: self.presence,
            formats: PhantomData,
        }
    }
}

impl<S> fmt::Debug for File<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File")
            .field("origin", &self.origin)
            .field("presence", &self.presence)
            .finish()
    }
}

impl<S: FormatSet> Source for File<S> {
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
        let parsed = extension(path).and_then(|extension| S::parse_by_extension(extension, &text));

        parsed_at(parsed, path).map(Some)
    }

    fn presence(&self) -> Presence {
        self.presence
    }
}

/// An in-memory document, parsed with the first format of the set `S` at each read, so a
/// reload keeps it.
pub(crate) struct Memory<S> {
    origin: Origin,
    text: Arc<str>,
    formats: PhantomData<fn() -> S>,
}

impl<S: FormatSet> Memory<S> {
    /// The document `text`, parsed with the first format of `S` and labelled `<in-memory>`.
    pub(crate) fn first(text: impl Into<Arc<str>>) -> Self {
        Self {
            origin: Origin::Memory(Cow::Borrowed(IN_MEMORY)),
            text: text.into(),
            formats: PhantomData,
        }
    }
}

impl<S> Clone for Memory<S> {
    fn clone(&self) -> Self {
        Self {
            origin: self.origin.clone(),
            text: Arc::clone(&self.text),
            formats: PhantomData,
        }
    }
}

impl<S> fmt::Debug for Memory<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Memory")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl<S: FormatSet> Source for Memory<S> {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    /// Fails with [`ConfigError::UnsupportedFormat`] when `S` is empty.
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        let label = self.origin.to_string();

        parsed_at(S::parse_first(&self.text), Path::new(&label)).map(Some)
    }
}

/// The extension of `path`, when it has a UTF-8 one.
fn extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|extension| extension.to_str())
}

/// What a set parsed at `path`: a parse failure is [`ConfigError::Parse`], and no format to
/// parse with is [`ConfigError::UnsupportedFormat`].
fn parsed_at(
    parsed: Option<Result<ConfigValue, TemplateError>>,
    path: &Path,
) -> Result<ConfigValue, ConfigError> {
    match parsed {
        Some(Ok(value)) => Ok(value),
        Some(Err(source)) => Err(ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        }),
        None => Err(ConfigError::UnsupportedFormat {
            path: path.to_path_buf(),
        }),
    }
}
