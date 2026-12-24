//! A config file as a source, its format picked statically from a set.

use std::fmt;
use std::io::ErrorKind;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use super::origin::{Origin, Presence};
use super::source::{Source, parsed_at};
#[cfg(feature = "write")]
use super::write::WriteTarget;
use crate::format::{ConfigFormats, Enabled, Format, claims, parse_by_extension, parse_first};
#[cfg(feature = "write")]
use crate::format::{FormatId, Key, first_id, writer_by_extension};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::{ConfigValue, WatchHint};

/// How a source picks its parser from its format set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    /// The format that claims the file's extension.
    Extension,
    /// The set's first format, whatever the extension.
    First,
}

/// Whether a file may be written back. Without the `write` feature it holds nothing, so the
/// sources that carry it need no feature gate of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Writable(#[cfg(feature = "write")] pub(crate) bool);

/// A file parsed by a format of the set `S`, picked statically.
///
/// [`File::new(path, Toml)`](File::new) parses with one named format whatever the extension.
/// [`File::<S>::by_extension(path)`](File::by_extension) parses with the format of `S` that
/// claims the extension, so `File::<Enabled>::by_extension("app.yaml")` is read as YAML.
pub struct File<S = Enabled> {
    origin: Origin,
    presence: Presence,
    pick: Pick,
    writable: Writable,
    formats: PhantomData<fn() -> S>,
}

impl<F: Format + ConfigFormats> File<F> {
    /// A required file parsed with `format`, whatever its extension.
    pub fn new(path: impl Into<PathBuf>, _format: F) -> Self {
        Self::first(path)
    }
}

impl<S: ConfigFormats> File<S> {
    /// A required file whose format `S` picks by extension. Fails with
    /// [`ConfigErrorKind::UnsupportedFormat`] when the path has no extension or no format of `S`
    /// claims it.
    pub fn by_extension(path: impl Into<PathBuf>) -> Result<Self, ConfigError> {
        let path = path.into();

        if !extension(&path).is_some_and(claims::<S>) {
            return Err(ConfigErrorKind::UnsupportedFormat { path }.into());
        }

        Ok(Self::picked(path, Pick::Extension))
    }

    /// A required file parsed with the first format of `S`, whatever its extension.
    pub(crate) fn first(path: impl Into<PathBuf>) -> Self {
        Self::picked(path.into(), Pick::First)
    }

    /// This file, skipped when absent.
    #[must_use]
    pub fn optional(self) -> Self {
        Self {
            presence: Presence::Optional,
            ..self
        }
    }

    /// This file, as one the application may write settings back to. A run that layers it,
    /// present or absent, records it as a write target, which
    /// [`Reloader::write_targets`](crate::Reloader::write_targets) lists.
    #[cfg(feature = "write")]
    #[must_use]
    pub fn writable(self) -> Self {
        self.marked(Writable(true))
    }

    /// This file with the write mark `writable`.
    pub(crate) fn marked(self, writable: Writable) -> Self {
        Self { writable, ..self }
    }

    fn picked(path: PathBuf, pick: Pick) -> Self {
        Self {
            origin: Origin::File(path),
            presence: Presence::Required,
            pick,
            writable: Writable::default(),
            formats: PhantomData,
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
            pick: self.pick,
            writable: self.writable,
            formats: PhantomData,
        }
    }
}

impl<S> fmt::Debug for File<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = f.debug_struct("File");

        debug
            .field("origin", &self.origin)
            .field("presence", &self.presence)
            .field("pick", &self.pick);
        #[cfg(feature = "write")]
        debug.field("writable", &self.writable.0);

        debug.finish()
    }
}

impl<S: ConfigFormats> Source for File<S> {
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
                return Err(ConfigErrorKind::Io {
                    path: path.to_path_buf(),
                    source,
                }
                .into());
            }
        };
        let parsed = match self.pick {
            Pick::Extension => {
                extension(path).and_then(|extension| parse_by_extension::<S>(extension, &text))
            }
            Pick::First => parse_first::<S>(&text),
        };

        parsed_at(parsed, &self.origin).map(Some)
    }

    fn presence(&self) -> Presence {
        self.presence
    }

    /// The file, even while it is absent, so a watcher sees it created.
    fn watch(&self) -> Option<WatchHint> {
        Some(WatchHint::File(self.path().to_path_buf()))
    }

    /// The file when it is [`writable`](File::writable), written with the format of `S` that
    /// [writes](crate::format::writer_by_extension) its extension, or with the set's first
    /// format when it names one. `None` when it is not writable or no format of `S` claims
    /// it.
    #[cfg(feature = "write")]
    fn write_target(&self) -> Option<WriteTarget> {
        if !self.writable.0 {
            return None;
        }

        let path = self.path();
        let format = match self.pick {
            Pick::Extension => extension(path).and_then(writer_by_extension::<S>),
            Pick::First => first_id::<S>(),
        }?;

        Some(WriteTarget::new(path, format))
    }

    /// The format of `S` that reads the file, as [`read`](Source::read) picks it.
    #[cfg(feature = "write")]
    fn read_format(&self) -> Option<FormatId> {
        match self.pick {
            Pick::Extension => extension(self.path())
                .and_then(|extension| S::find_reader(Key::Extension(extension)))
                .and_then(S::id),
            Pick::First => first_id::<S>(),
        }
    }
}

/// The extension of `path`, when it has a UTF-8 one.
fn extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|extension| extension.to_str())
}
