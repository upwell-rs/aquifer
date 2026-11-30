//! A format as a type ([`Format`]) and with its type erased ([`AnyFormat`]).

use std::fmt;

use super::FormatId;
use crate::{ConfigValue, TemplateError};

/// A config text format, implemented by a stateless type (usually a unit struct).
pub trait Format: 'static {
    /// The format's identifier.
    const ID: FormatId;

    /// The file extensions this format claims by default, without the dot.
    const EXTENSIONS: &'static [&'static str];

    /// Parses source text into the normalized tree, parsing `${…}` in every string leaf.
    fn parse(text: &str) -> Result<ConfigValue, TemplateError>;
}

/// A format's parser, as a `fn` pointer.
type Parse = fn(&str) -> Result<ConfigValue, TemplateError>;

/// One format with its type erased: its id, its extensions and its parser. `Copy`, with no
/// allocation.
#[derive(Clone, Copy)]
pub struct AnyFormat {
    id: FormatId,
    extensions: &'static [&'static str],
    parse: Parse,
}

impl AnyFormat {
    /// Erases the format `F`.
    pub fn of<F: Format>() -> Self {
        Self {
            id: F::ID,
            extensions: F::EXTENSIONS,
            parse: F::parse,
        }
    }

    /// The format's identifier.
    pub fn id(self) -> FormatId {
        self.id
    }

    /// The file extensions the format claims by default, without the dot.
    pub fn extensions(self) -> &'static [&'static str] {
        self.extensions
    }

    /// Parses `text` with the format.
    pub fn parse(self, text: &str) -> Result<ConfigValue, TemplateError> {
        (self.parse)(text)
    }
}

impl fmt::Debug for AnyFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnyFormat")
            .field("id", &self.id)
            .field("extensions", &self.extensions)
            .finish_non_exhaustive()
    }
}
