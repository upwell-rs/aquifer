//! [`Codec`]: reading a Rust value out of the config tree through a [`ConfigReader`].
//!
//! A `Codec` reads one value with the reader's accessors, which resolve placeholders, apply
//! the coercion rules and stamp errors with the node's path. With the `serde` feature the
//! reader can also hand its node to serde (`ConfigReader::serde`), sharing the same
//! [`ResolveCtx`](crate::ResolveCtx), so one read keeps one set of budgets whichever way each
//! part of it is decoded.

#[cfg(feature = "serde")]
mod bridge;
mod cursor;
mod decode;
mod impls;
mod reader;

#[cfg(feature = "serde")]
pub use bridge::Serde;
pub use cursor::{MapReader, SeqReader};
pub(crate) use decode::decode_in_with_dependencies;
pub use decode::{decode, decode_in};
pub use reader::{ConfigReader, NodeKind};

use crate::error::{TemplateError, TemplateErrorKind};
use crate::resolve::Resolve;

/// A type that can be read out of the config tree.
///
/// `decode` reads the node the reader points at; `absent` gives the value for a field that is
/// not in the tree at all. The resolver set `R` is a type parameter of each method, so a
/// read is dispatched statically through it.
///
/// ```
/// use aquifer::{Codec, ConfigReader, ConfigValue, Resolve, ResolveCtx, ResolverChain, TemplateError};
///
/// /// A listener read from `{ host = "..", port = .. }`.
/// #[derive(Debug, PartialEq)]
/// struct Listener {
///     host: String,
///     port: u16,
///     backlog: Option<u32>,
/// }
///
/// impl Codec for Listener {
///     fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
///         Ok(Self {
///             host: reader.get("host")?,
///             port: reader.get("port")?,
///             backlog: reader.get("backlog")?,
///         })
///     }
/// }
///
/// let tree = ConfigValue::Table(vec![
///     ("host".to_string(), ConfigValue::parsed_str("localhost")?),
///     ("port".to_string(), ConfigValue::parsed_str("${PORT:8080}")?),
/// ]);
/// let resolvers = ResolverChain::empty();
/// let mut ctx = ResolveCtx::new(&tree, &resolvers);
///
/// let listener = Listener::decode(ConfigReader::new(&tree, &mut ctx))?;
///
/// assert_eq!(listener, Listener { host: "localhost".to_string(), port: 8080, backlog: None });
/// # Ok::<(), TemplateError>(())
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be read out of the config tree",
    label = "not a `Codec`",
    note = "derive `Config`, implement `Codec`, use `aquifer::codec_via_serde!` for a serde type of your own, or read a serde type from another crate as `aquifer::Serde<T>`"
)]
pub trait Codec: Sized {
    /// Reads the value at the reader's node.
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError>;

    /// The value for a field that is absent from the tree, `path` being where it would be.
    ///
    /// An error by default ([`TemplateErrorKind::Missing`] at `path`); `Option<T>` returns
    /// `None`.
    fn absent<R: Resolve>(path: &str) -> Result<Self, TemplateError> {
        Err(at_path(path, TemplateErrorKind::Missing))
    }
}

/// Stamps `kind` with `path`, or leaves it bare at the root, whose path is empty.
fn at_path(path: &str, kind: TemplateErrorKind) -> TemplateError {
    if path.is_empty() {
        TemplateError::Bare(kind)
    } else {
        TemplateError::at(path, kind)
    }
}

#[cfg(test)]
mod tests;
