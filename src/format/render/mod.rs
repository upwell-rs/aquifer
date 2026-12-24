//! Writing a tree back to text: the errors, the static render sets and the helpers the
//! built-in formats share.

mod error;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs",
    feature = "write"
))]
pub(super) mod limits;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs",
    feature = "write"
))]
pub(super) mod node;
mod set;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
pub(super) mod writer;

#[cfg(feature = "write")]
pub(crate) use error::REPEATED_KEY;
pub use error::{RenderError, RenderErrorKind};
pub use set::RenderSet;
