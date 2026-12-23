//! Errors of parsing, placeholder resolution and typed reads.

mod parse;

use serde::de::{Expected, Unexpected};
use thiserror::Error;

use crate::format::FormatError;
use crate::provider::ProviderError;

/// An error from config parsing, placeholder resolution, or typed deserialization.
///
/// Most failures carry the dotted path of the offending node (`At`) so a message
/// reads like `at 'server.port': cannot parse resolved value as u16`. Failures that occur
/// before a node path is known (template parsing) surface the bare [`TemplateErrorKind`].
#[derive(Debug, Error)]
#[non_exhaustive]
#[must_use]
pub enum TemplateError {
    #[error("at '{path}': {kind}")]
    At {
        path: String,
        /// Boxed to keep a `Result` of this error small.
        #[source]
        kind: Box<TemplateErrorKind>,
    },

    /// Boxed to keep a `Result` of this error small.
    #[error(transparent)]
    Bare(Box<TemplateErrorKind>),
}

impl From<TemplateErrorKind> for TemplateError {
    fn from(kind: TemplateErrorKind) -> Self {
        TemplateError::Bare(Box::new(kind))
    }
}

impl TemplateError {
    /// Wraps a kind with the dotted node path it occurred at.
    pub fn at(path: impl Into<String>, kind: TemplateErrorKind) -> Self {
        TemplateError::At {
            path: path.into(),
            kind: Box::new(kind),
        }
    }

    /// What went wrong, with or without a node path.
    #[must_use]
    pub fn kind(&self) -> &TemplateErrorKind {
        match self {
            Self::At { kind, .. } | Self::Bare(kind) => kind,
        }
    }
}

/// serde's default messages quote the rejected input (`invalid type: string "hunter2"`), and
/// that input is often a resolved placeholder. These overrides name only its kind, so no
/// config value reaches an error. A `Deserialize` impl that formats a value into
/// [`custom`](serde::de::Error::custom) itself is beyond aquifer's reach.
impl serde::de::Error for TemplateError {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        TemplateErrorKind::Message(msg.to_string()).into()
    }

    fn invalid_type(unexpected: Unexpected<'_>, expected: &dyn Expected) -> Self {
        Self::custom(format_args!(
            "invalid type: {}, expected {expected}",
            unexpected_kind(&unexpected)
        ))
    }

    fn invalid_value(unexpected: Unexpected<'_>, expected: &dyn Expected) -> Self {
        Self::custom(format_args!(
            "invalid value: {}, expected {expected}",
            unexpected_kind(&unexpected)
        ))
    }

    fn unknown_variant(_variant: &str, expected: &'static [&'static str]) -> Self {
        if expected.is_empty() {
            return Self::custom("unknown variant, there are no variants");
        }

        Self::custom(format_args!(
            "unknown variant, expected one of `{}`",
            expected.join("`, `")
        ))
    }
}

/// What kind of input serde rejected, without the input itself.
fn unexpected_kind(unexpected: &Unexpected<'_>) -> &'static str {
    match unexpected {
        Unexpected::Bool(_) => "a boolean",
        Unexpected::Unsigned(_) | Unexpected::Signed(_) => "an integer",
        Unexpected::Float(_) => "a floating point number",
        Unexpected::Char(_) => "a character",
        Unexpected::Str(_) => "a string",
        Unexpected::Bytes(_) => "a byte array",
        Unexpected::Unit => "a unit value",
        Unexpected::Option => "an optional value",
        Unexpected::NewtypeStruct => "a newtype struct",
        Unexpected::Seq => "a sequence",
        Unexpected::Map => "a map",
        Unexpected::Enum => "an enum",
        Unexpected::UnitVariant => "a unit variant",
        Unexpected::NewtypeVariant => "a newtype variant",
        Unexpected::TupleVariant => "a tuple variant",
        Unexpected::StructVariant => "a struct variant",
        Unexpected::Other(_) => "an unexpected value",
    }
}

/// The specific failure, kept separate from path context so the same kind can be
/// reported with or without a node path.
#[derive(Debug, Error)]
#[non_exhaustive]
#[must_use]
pub enum TemplateErrorKind {
    #[error("unterminated placeholder: expected '}}' to close '${{'")]
    UnterminatedPlaceholder,

    #[error("no value for placeholder '{key}' (no env var, config path, or default)")]
    MissingPlaceholder { key: String },

    #[error(
        "no resolver registered for namespace placeholder '{key}' (and no default was given) — \
         is the namespace wired up? (for `${{@dir}}`, register a `DirectoriesResolver` with \
         `ConfigManager::with_resolver`)"
    )]
    UnknownNamespaceKey { key: String },

    #[error("placeholder '{key}' references a value that is not a string")]
    NotStringRenderable { key: String },

    #[error("resolution cycle: {} -> {key}", .chain.join(" -> "))]
    ResolutionCycle { chain: Vec<String>, key: String },

    #[error(
        "placeholder resolution exceeded the maximum depth of {limit} (chain too long or deeply nested)"
    )]
    ResolutionDepthExceeded { limit: usize },

    #[error(
        "placeholder resolution for one configuration deserialization exceeded the aggregate work budget of {limit} steps"
    )]
    ResolutionBudgetExceeded { limit: usize },

    #[error(
        "aggregate rendered template output for one configuration deserialization exceeds {limit} bytes"
    )]
    RenderedOutputTooLarge { limit: usize },

    #[error("a templated placeholder can only produce a string, but a {target} was expected here")]
    PartialInNonString { target: &'static str },

    // Placeholder results commonly contain credentials. Never retain the rejected
    // value in an error: reload errors are logged by default.
    #[error("cannot parse resolved value as {target}")]
    ParseAs { target: &'static str },

    #[error("resolved value is out of range for {target}")]
    OutOfRange { target: &'static str },

    /// A value the read needs is absent from the tree, such as a field that is not an
    /// `Option` (see [`Codec::absent`](crate::Codec::absent)).
    #[error("missing value")]
    Missing,

    #[error("expected {expected}, found {found}")]
    TypeMismatch {
        expected: &'static str,
        found: &'static str,
    },

    /// A resolver owns the placeholder's key but failed to answer it. The key is the
    /// placeholder key, never a resolved value.
    #[error("resolver failed for placeholder '{key}': {source}")]
    Provider {
        key: String,
        #[source]
        source: ProviderError,
    },

    /// A format parser rejected the source text: where, and a fixed description when the
    /// format has one, never the text itself. The [`FormatError`] is also the source, so a
    /// caller walking the chain finds it.
    #[error("{0}")]
    Syntax(#[source] FormatError),

    #[error("{0}")]
    Message(String),
}

#[cfg(all(test, feature = "serde"))]
mod tests;
