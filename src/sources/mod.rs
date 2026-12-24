//! Sources, origins and the plans that request them.
//!
//! A [`Source`] is one readable piece of configuration that carries its own parser: a
//! [`File`], an in-memory [`Memory`] document, the prefixed environment variables of [`Env`],
//! or a type of your own. A [`Plan`] decides which
//! sources to read, in rounds: [`Files`] searches a directory by base name, [`Single`] reads
//! one source, and plans compose. With the `profiles` feature, `ProfilePlan` loads a root file
//! chosen by an environment, then the profiles a `Select` picks beside it. The manager runs a
//! plan at load, keeps its final state, and runs it again at every reload.
//!
//! A format is a type, never a value. A run reads with the manager's
//! [`ConfigFormats`](crate::ConfigFormats) `S`, every plan is a [`Plan<S>`](Plan), and a file's format
//! is picked through `S` statically.

mod compose;
pub(crate) mod engine;
mod env;
mod file;
mod files;
mod origin;
mod pattern;
mod plan;
#[cfg(feature = "profiles")]
mod profile;
mod source;
#[cfg(feature = "write")]
pub(crate) mod write;

pub use compose::{BoxedPlan, Chain, Plans, Sources};
pub use env::{Env, EnvError};
pub use file::File;
pub use files::{Files, Inherit, Narrowing};
pub use origin::{Origin, Presence};
pub use pattern::{FilePattern, InvalidName, PatternError};
pub use plan::{Flow, Nothing, Phase, Plan, Probe, Read, Requests, Round, Single};
#[cfg(feature = "profiles")]
pub use profile::{ProfilePlan, Select, Selector};
pub use source::{Memory, Source};
#[cfg(feature = "write")]
pub use write::WriteTarget;

#[cfg(test)]
pub(crate) mod tests;
