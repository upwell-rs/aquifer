//! Tuples of up to six elements, read from an array node. Like serde, a shorter array is an
//! error and the elements after the last one are not read.

use crate::codec::{Codec, ConfigReader};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::resolve::Resolve;

/// The error for an array that ends at `len` elements, short of a tuple of `size`, worded as
/// serde words it.
fn too_short(len: usize, size: usize) -> TemplateError {
    TemplateErrorKind::Message(format!(
        "invalid length {len}, expected a tuple of size {size}"
    ))
    .into()
}

/// One tuple impl per arity: `size => (index Type ...)`.
macro_rules! tuple_codec {
    ($($size:literal => ($($index:literal $name:ident)+))+) => {
        $(
            impl<$($name: Codec),+> Codec for ($($name,)+) {
                fn decode<R: Resolve>(
                    reader: ConfigReader<'_, '_, R>,
                ) -> Result<Self, TemplateError> {
                    let mut seq = reader.seq()?;

                    Ok(($(
                        $name::decode(seq.next().ok_or_else(|| too_short($index, $size))?)?,
                    )+))
                }
            }
        )+
    };
}

tuple_codec! {
    1 => (0 T0)
    2 => (0 T0 1 T1)
    3 => (0 T0 1 T1 2 T2)
    4 => (0 T0 1 T1 2 T2 3 T3)
    5 => (0 T0 1 T1 2 T2 3 T3 4 T4)
    6 => (0 T0 1 T1 2 T2 3 T3 4 T4 5 T5)
}
