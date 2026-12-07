//! Writing an edit back into a document of a format: the per-format editor, the static edit
//! sets that find it, the recorded edits replayed onto it, and the whole-document rewrite every
//! rendering format can use.

mod document;
mod edits;
#[cfg(any(feature = "json", feature = "json5", feature = "sonic-rs"))]
mod jsonc;
mod rewrite;
mod set;
pub(crate) mod surgery;

pub use document::{Document, Edit};
pub(crate) use edits::EditFn;
pub use edits::Edits;
#[cfg(any(feature = "json", feature = "json5", feature = "sonic-rs"))]
pub(super) use jsonc::Dialect;
#[cfg(any(feature = "json", feature = "json5", feature = "sonic-rs"))]
pub use jsonc::JsonDocument;
pub use rewrite::Rewrite;
pub use set::EditSet;

/// Every built-in format edits, so [`Enabled`](super::Enabled) is an [`EditSet`] under every
/// combination of format features: removing a built-in format's `Edit` impl fails the build.
const _: () = {
    const fn edits<S: EditSet>() {}

    edits::<super::Enabled>()
};
