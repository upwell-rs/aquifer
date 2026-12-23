//! Why a format cannot write a tree.

use std::fmt;

use thiserror::Error;

use crate::format::FormatId;

/// A tree a [`Render`](crate::format::Render) format cannot write: the format, the dotted path to
/// the offending node and the reason.
///
/// A format reports a node it cannot represent instead of writing something else, such as `null`
/// in TOML or an integer past its range. The error never holds a config value, since values
/// commonly hold credentials and errors are logged; the path names table keys and array indices
/// only.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("cannot render {format} {}: {kind}", At(.path))]
pub struct RenderError {
    format: FormatId,
    path: String,
    kind: RenderErrorKind,
}

impl RenderError {
    /// The error of `format` at the node `path` (dotted keys with `[index]` for array items,
    /// such as `servers[0].port`, empty for the root).
    pub fn new(format: FormatId, path: impl Into<String>, kind: RenderErrorKind) -> Self {
        Self {
            format,
            path: path.into(),
            kind,
        }
    }

    /// The format that cannot write the tree.
    pub fn format(&self) -> FormatId {
        self.format
    }

    /// The dotted path to the offending node, empty for the root.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Why the node cannot be written.
    pub fn kind(&self) -> RenderErrorKind {
        self.kind
    }
}

/// The reason for a table that holds a key twice.
pub(crate) const REPEATED_KEY: &str = "the table repeats this key";

/// Why a format cannot write a node, the reason of a [`RenderError`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RenderErrorKind {
    /// The format has no null, as TOML.
    #[error("the format has no null")]
    Null,

    /// The integer is outside the range the format reads back.
    #[error("the integer is outside the format's range ({range})")]
    IntOutOfRange {
        /// The range the format can write, such as `"i64"`.
        range: &'static str,
    },

    /// The float is infinite or NaN, which the format cannot write.
    #[error("the format cannot write a non-finite float")]
    NonFiniteFloat,

    /// The format's document must be a table, as in TOML, but the root is not.
    #[error("the document root must be a table")]
    RootNotTable,

    /// The table holds this key twice, which a document cannot express.
    #[error("{}", REPEATED_KEY)]
    DuplicateKey,

    /// Any other reason, as a fixed description, so it can never carry a value.
    #[error("{0}")]
    Unsupported(&'static str),
}

/// A node's location in a message: `at 'a.b'`, or `at the root`.
struct At<'a>(&'a str);

impl fmt::Display for At<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("at the root");
        }

        write!(f, "at '{}'", self.0)
    }
}
