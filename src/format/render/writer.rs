//! Rendering a tree through a format's [`Encode`] impl.

use upwell_format::Encode;

use super::limits::Limits;
use super::node::Node;
use super::{RenderError, RenderErrorKind};
use crate::ConfigValue;
use crate::format::FormatId;

/// Renders `value` with a serde writer, after checking it against the format's `limits`.
///
/// The writer's own error is dropped rather than kept as a source: its message may quote the
/// node it rejected, and a [`RenderError`] never holds a value. The checks run first, so the
/// writer rejecting a checked tree is a gap in `limits`, reported at the root.
pub(in crate::format) fn render_with<'a, E>(
    format: FormatId,
    limits: &Limits,
    value: &'a ConfigValue,
    write: impl FnOnce(&Node<'a>) -> Result<String, E>,
) -> Result<String, RenderError> {
    limits.check(format, value)?;

    write(&Node(value)).map_err(|_| {
        RenderError::new(
            format,
            "",
            RenderErrorKind::Unsupported("the format's writer rejected the tree"),
        )
    })
}

/// Renders `value` with the writer of format `W`, after checking it against `W`'s
/// [`LIMITS`](crate::format::Format::LIMITS). The writer's error is dropped, as in
/// [`render_with`].
pub(in crate::format) fn render_as<W>(value: &ConfigValue) -> Result<String, RenderError>
where
    W: for<'a> Encode<Node<'a>>,
{
    render_with(W::ID, &Limits::of(W::LIMITS), value, |node| {
        let bytes = W::encode(node).map_err(drop)?;

        String::from_utf8(bytes).map_err(drop)
    })
}
