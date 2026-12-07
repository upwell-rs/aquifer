//! The built-in [`Codec`](super::Codec) impls. Each decodes the way its serde `Deserialize`
//! impl reads through `ValueDeserializer`, with the same coercions and errors; the agreement
//! table in `codec/tests` holds them to that.
//!
//! Under `serde-blanket` every impl here is compiled out: the blanket impl covers each type
//! serde can read, and [`ConfigValue`](crate::ConfigValue) (`raw`), which has no `Deserialize`
//! impl, cannot keep one beside it, since it is defined in `aquifer-value`.

#[cfg(all(feature = "serde", not(feature = "serde-blanket")))]
mod bridged;
#[cfg(not(feature = "serde-blanket"))]
mod collection;
#[cfg(not(feature = "serde-blanket"))]
mod raw;
#[cfg(not(feature = "serde-blanket"))]
mod scalar;
#[cfg(not(feature = "serde-blanket"))]
mod tuple;
#[cfg(not(feature = "serde-blanket"))]
mod wrapper;
#[cfg(all(feature = "zeroize", not(feature = "serde-blanket")))]
mod zeroizing;
