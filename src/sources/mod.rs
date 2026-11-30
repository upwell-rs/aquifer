//! Sources, origins and the plans that request them (crate-private until the public API
//! lands).

pub(crate) mod engine;
mod origin;
mod plan;
mod source;

pub(crate) use plan::{Flow, Nothing, Phase, Plan, Requests, Round, Single};
pub(crate) use source::{File, IN_MEMORY, Memory};

#[cfg(test)]
pub(crate) mod tests;
