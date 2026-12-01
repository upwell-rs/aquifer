//! Sources, origins and the plans that request them.
//!
//! A [`Source`] is one readable piece of configuration that carries its own parser: a
//! [`File`], an in-memory [`Memory`] document, or a type of your own. A [`Plan`] decides which
//! sources to read, in rounds: [`Files`] searches a directory by base name, [`Single`] reads
//! one source, and plans compose. The manager runs a plan at load, keeps its final state, and
//! runs it again at every reload.
//!
//! A format is a type, never a value. A run reads with the manager's
//! [`FormatSet`](crate::FormatSet) `S`, every plan is a [`Plan<S>`](Plan), and a file's format
//! is picked through `S` statically.

mod compose;
pub(crate) mod engine;
mod files;
mod origin;
mod pattern;
mod plan;
mod profile;
mod source;

pub use compose::{BoxedPlan, Chain, Plans, Sources};
pub use files::{Files, Inherit, Narrowing};
pub use origin::{Origin, Presence};
pub use pattern::{FilePattern, InvalidName, PatternError};
pub use plan::{Flow, Nothing, Phase, Plan, Probe, Read, Requests, Round, Single};
#[doc(hidden)]
pub use profile::{ProfilePlan, Select, Selector};
pub use source::{File, Memory, Source};

#[cfg(test)]
pub(crate) mod tests;
