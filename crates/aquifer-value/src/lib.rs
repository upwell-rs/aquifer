//! The configuration value tree behind [aquifer](https://docs.rs/aquifer), and the parsing
//! that builds it: the [`ConfigValue`] tree, its `${…}` templates, and the reading of a
//! document with one of a set's [`Format`]s. The formats are `upwell-format`'s, each behind its
//! feature.
//!
//! Most applications want `aquifer`, which re-exports everything here at its own paths. This
//! crate exists so that code which only parses, such as aquifer's macros, parses with exactly
//! the code aquifer reads files with.
//!
//! [`Format`]: format::Format

mod error;
pub mod format;
mod parse;
mod value;

pub use error::{ParseError, ParseErrorKind};
pub use value::{ConfigStr, ConfigValue, Placeholder, Segment, StaticValue};
#[doc(hidden)]
pub use value::{StrKind, ToValueError, lookup_path, to_value};
