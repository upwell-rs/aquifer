//! The built-in [`Codec`](super::Codec) impls. Each decodes the way its serde `Deserialize`
//! impl reads through `ValueDeserializer`, with the same coercions and errors; the agreement
//! table in `codec/tests` holds them to that.
//!
//! Under `serde-blanket` every impl of a type serde can read is compiled out, since the
//! blanket impl covers it; only [`ConfigValue`](crate::ConfigValue), which has no
//! `Deserialize` impl, keeps its own (`raw`).

#[cfg(all(feature = "serde", not(feature = "serde-blanket")))]
mod bridged;
#[cfg(not(feature = "serde-blanket"))]
mod collection;
mod raw;
#[cfg(not(feature = "serde-blanket"))]
mod scalar;
#[cfg(not(feature = "serde-blanket"))]
mod tuple;
#[cfg(not(feature = "serde-blanket"))]
mod wrapper;
#[cfg(all(feature = "zeroize", not(feature = "serde-blanket")))]
mod zeroizing;
