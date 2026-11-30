//! Sources, origins and the plans that request them (crate-private until the public API
//! lands).

mod origin;
mod source;

pub(crate) use origin::Presence;
pub(crate) use source::{File, Memory, Source};

#[cfg(test)]
mod tests;
