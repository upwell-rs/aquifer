//! Sources, origins and the plans that request them (crate-private until the public API
//! lands).

pub(crate) mod engine;
mod files;
mod origin;
mod pattern;
mod plan;
mod profile;
mod source;

pub(crate) use files::Files;
pub(crate) use pattern::FilePattern;
pub(crate) use plan::{Flow, Nothing, Phase, Plan, Requests, Round, Single};
pub(crate) use profile::{ProfilePlan, Select, Selector};
pub(crate) use source::{IN_MEMORY, Memory};

#[cfg(test)]
pub(crate) mod tests;
