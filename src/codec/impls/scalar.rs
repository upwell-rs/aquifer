//! Booleans, characters, numbers and strings.

use std::path::PathBuf;

use crate::codec::{Codec, ConfigReader};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::resolve::Resolve;

impl Codec for bool {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.bool_value()
    }
}

impl Codec for char {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.char_value()
    }
}

/// Fixed-width integers, narrowed from the tree's `i128` with errors naming the type.
macro_rules! int_codec {
    ($($ty:ty),+) => {
        $(
            impl Codec for $ty {
                fn decode<R: Resolve>(
                    mut reader: ConfigReader<'_, '_, R>,
                ) -> Result<Self, TemplateError> {
                    reader.int_as(stringify!($ty))
                }
            }
        )+
    };
}

int_codec!(i8, i16, i32, i64, i128, u8, u16, u32, u64, u128);

/// Pointer-sized integers read as serde reads them: through the 64-bit width, whose name the
/// errors carry, then converted, which can fail only where a pointer is narrower than 64 bits.
macro_rules! pointer_int_codec {
    ($ty:ty => $wide:ty) => {
        impl Codec for $ty {
            fn decode<R: Resolve>(
                mut reader: ConfigReader<'_, '_, R>,
            ) -> Result<Self, TemplateError> {
                let wide: $wide = reader.int_as(stringify!($wide))?;

                <$ty>::try_from(wide).map_err(|_| {
                    TemplateErrorKind::Message(
                        concat!("invalid value: an integer, expected ", stringify!($ty))
                            .to_string(),
                    )
                    .into()
                })
            }
        }
    };
}

pointer_int_codec!(isize => i64);
pointer_int_codec!(usize => u64);

impl Codec for f32 {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.float_value("f32").map(|f| f as f32)
    }
}

impl Codec for f64 {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.float_value("f64")
    }
}

impl Codec for String {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.str()
    }
}

impl Codec for Box<str> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.str().map(String::into_boxed_str)
    }
}

impl Codec for PathBuf {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.str().map(PathBuf::from)
    }
}
