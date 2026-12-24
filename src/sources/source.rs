//! The [`Source`] trait, readable pieces of configuration that carry their own parser, and
//! in-memory documents.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::origin::{Origin, Presence};
#[cfg(feature = "write")]
use super::write::WriteTarget;
#[cfg(feature = "write")]
use crate::format::FormatId;
use crate::format::{ConfigFormats, Enabled, Format, Nil, parse_first};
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

/// What a set parsed for the source at `origin`: a parse failure is [`ConfigErrorKind::Parse`],
/// and no format to parse with is [`ConfigErrorKind::UnsupportedFormat`].
pub(super) fn parsed_at(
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
