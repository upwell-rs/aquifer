//! The shared tree as a serde document, the inverse of the formats' readers, and rendering it
//! through a format's [`Encode`] impl.

use serde::{Serialize, Serializer};

use super::limits::Limits;
use super::{RenderError, RenderErrorKind};
use crate::ConfigValue;
use crate::format::FormatId;
use upwell_format::Encode;

/// A node of the tree as serde sees it. A string leaf is written as its source text, so its
/// placeholders stay `${…}` and are never resolved.
pub(in crate::format) struct Node<'a>(pub(in crate::format) &'a ConfigValue);

impl Serialize for Node<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            ConfigValue::Null => serializer.serialize_none(),
            ConfigValue::Bool(b) => serializer.serialize_bool(*b),
            ConfigValue::Int(int) => serialize_int(*int, serializer),
            ConfigValue::Float(float) => serializer.serialize_f64(*float),
            ConfigValue::Str(text) => serializer.serialize_str(&text.to_source()),
            ConfigValue::Array(items) => serializer.collect_seq(items.iter().map(Node)),
            ConfigValue::Table(entries) => {
                serializer.collect_map(entries.iter().map(|(key, item)| (key, Node(item))))
            }
        }
    }
}

/// Writes `int` as the narrowest serde integer that holds it, which the format's reader gives
/// back as the same integer.
fn serialize_int<S: Serializer>(int: i128, serializer: S) -> Result<S::Ok, S::Error> {
    if let Ok(signed) = i64::try_from(int) {
        return serializer.serialize_i64(signed);
    }

    if let Ok(unsigned) = u64::try_from(int) {
        return serializer.serialize_u64(unsigned);
    }

    serializer.serialize_i128(int)
}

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
