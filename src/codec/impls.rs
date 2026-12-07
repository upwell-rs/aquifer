//! The built-in [`Codec`](super::Codec) impls. Each decodes the way its serde `Deserialize`
//! impl reads through `ValueDeserializer`, with the same coercions and errors; the agreement
//! table in `codec/tests` holds them to that.

#[cfg(feature = "serde")]
mod bridged;
mod collection;
mod scalar;
mod tuple;
mod wrapper;
#[cfg(feature = "zeroize")]
mod zeroizing;
