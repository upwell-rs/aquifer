//! Readable pieces of configuration that carry their own parser: files and in-memory
//! documents.

use std::borrow::Cow;
use std::fmt;
use std::io::ErrorKind;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::origin::{Origin, Presence};
#[cfg(feature = "write")]
use super::write::WriteTarget;
use crate::format::{ConfigFormats, Enabled, Format, Nil, claims, parse_by_extension, parse_first};
#[cfg(feature = "write")]
use crate::format::{FormatId, Key, first_id, writer_by_extension};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::{ConfigValue, ParseError, WatchHint};

/// The label of an in-memory document.
const IN_MEMORY: &str = "<in-memory>";

/// One readable piece of configuration that carries its own parser.
///
/// Implement it for a source aquifer does not ship, such as a remote store. A failure that is
/// not a parse error is [`ConfigErrorKind::Source`], whose cause must not carry a value it read.
pub trait Source: Send + Sync + 'static {
    /// Where it comes from.
    fn origin(&self) -> &Origin;

    /// Reads and parses it. `Ok(None)` means the item is absent (a file that does not exist);
    /// the engine then applies [`presence`](Self::presence). Any other failure is an error.
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError>;

    /// Whether absence fails the load. Defaults to [`Presence::Required`].
    fn presence(&self) -> Presence {
        Presence::Required
    }

    /// What a watcher should observe so that a change to it triggers a reload, recorded
    /// whether or not the source is present. Defaults to nothing.
    fn watch(&self) -> Option<WatchHint> {
        None
    }

    /// The file a write-back may edit for this source. Defaults to none.
    #[cfg(feature = "write")]
    fn write_target(&self) -> Option<WriteTarget> {
        None
    }

    /// The id of the format this source reads its [`write_target`](Self::write_target) with,
    /// when that is not the one it is written with: `Json5` reads a `.json` file that `Json`
    /// writes. An edit reads the file with it, before and after the change. Defaults to none,
    /// for a file read and written with one format.
    #[cfg(feature = "write")]
    fn read_format(&self) -> Option<FormatId> {
        None
    }
}

/// A shared source, so sources chosen at runtime can sit in one list.
impl<T: Source + ?Sized> Source for Arc<T> {
    fn origin(&self) -> &Origin {
        (**self).origin()
    }

    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        (**self).read()
    }

    fn presence(&self) -> Presence {
        (**self).presence()
    }

    fn watch(&self) -> Option<WatchHint> {
        (**self).watch()
    }

    #[cfg(feature = "write")]
    fn write_target(&self) -> Option<WriteTarget> {
        (**self).write_target()
    }

    #[cfg(feature = "write")]
    fn read_format(&self) -> Option<FormatId> {
        (**self).read_format()
    }
}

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

/// An in-memory document parsed with the first format of the set `S` at each read, so a reload
/// keeps it; or a tree built in code, as a `Memory<Nil>`.
pub struct Memory<S = Enabled> {
    origin: Origin,
    content: Content,
    formats: PhantomData<fn() -> S>,
}

/// What an in-memory source holds.
#[derive(Clone, Debug)]
enum Content {
    /// Text, parsed at each read.
    Text(Arc<str>),
    /// A tree, copied at each read.
    Tree(Arc<ConfigValue>),
}

impl<F: Format + ConfigFormats> Memory<F> {
    /// The document `text`, parsed with `format` and labelled `<in-memory>`.
    pub fn new(_format: F, text: impl Into<Arc<str>>) -> Self {
        Self::first(text)
    }
}

impl Memory<Nil> {
    /// An already built tree, for embedded defaults and tests. It parses nothing, so its set is
    /// [`Nil`].
    pub fn tree(value: ConfigValue) -> Self {
        Self::of(Content::Tree(Arc::new(value)))
    }
}

impl<S: ConfigFormats> Memory<S> {
    /// The document `text`, parsed with the first format of `S` and labelled `<in-memory>`.
    pub(crate) fn first(text: impl Into<Arc<str>>) -> Self {
        Self::of(Content::Text(text.into()))
    }

    /// This document under `label` instead of `<in-memory>`, in errors, logs and sources.
    #[must_use]
    pub fn labelled(self, label: impl Into<Cow<'static, str>>) -> Self {
        Self {
            origin: Origin::Memory(label.into()),
            ..self
        }
    }

    fn of(content: Content) -> Self {
        Self {
            origin: Origin::Memory(Cow::Borrowed(IN_MEMORY)),
            content,
            formats: PhantomData,
        }
    }
}

impl<S> Clone for Memory<S> {
    fn clone(&self) -> Self {
        Self {
            origin: self.origin.clone(),
            content: self.content.clone(),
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

impl<S: ConfigFormats> Source for Memory<S> {
    fn origin(&self) -> &Origin {
        &self.origin
    }

    /// Text in a `Memory` of an empty set fails with [`ConfigErrorKind::UnsupportedFormat`].
    fn read(&self) -> Result<Option<ConfigValue>, ConfigError> {
        match &self.content {
            Content::Text(text) => parsed_at(parse_first::<S>(text), &self.origin).map(Some),
            Content::Tree(tree) => Ok(Some(ConfigValue::clone(tree))),
        }
    }
}

/// The extension of `path`, when it has a UTF-8 one.
fn extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|extension| extension.to_str())
}

/// What a set parsed for the source at `origin`: a parse failure is [`ConfigErrorKind::Parse`],
/// and no format to parse with is [`ConfigErrorKind::UnsupportedFormat`].
fn parsed_at(
    parsed: Option<Result<ConfigValue, ParseError>>,
    origin: &Origin,
) -> Result<ConfigValue, ConfigError> {
    match parsed {
        Some(Ok(value)) => Ok(value),
        Some(Err(source)) => Err(ConfigErrorKind::Parse {
            origin: origin.clone(),
            source: source.into(),
        }
        .into()),
        None => Err(ConfigErrorKind::UnsupportedFormat {
            path: origin
                .path()
                .map_or_else(|| PathBuf::from(origin.to_string()), Path::to_path_buf),
        }
        .into()),
    }
}
