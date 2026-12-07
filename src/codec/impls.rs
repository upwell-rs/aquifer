//! The built-in [`Codec`](super::Codec) impls. Each decodes the way its serde `Deserialize`
//! impl reads through [`ValueDeserializer`](crate::ValueDeserializer), with the same coercions
//! and errors; the agreement table in `codec/tests` holds them to that.

mod bridged;
mod collection;
mod scalar;
mod tuple;
mod wrapper;
