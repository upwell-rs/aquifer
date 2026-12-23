//! Why the shared tree refused a document its parser accepted.
//!
//! A visitor can only fail with the parser's own error, whose text may also quote the document.
//! The reason is therefore recorded beside the error, on the thread that decodes, and never
//! looked for in that text.

use std::cell::Cell;

use serde::de;

thread_local! {
    /// The reason of the last rejection on this thread, until [`observed`] takes it.
    static REASON: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// A document the tree refuses, although its parser accepts it.
#[derive(Clone, Copy)]
pub(super) enum Rejection {
    /// A table holds two keys with the same text.
    RepeatedKey,
    /// A table key is null.
    NullKey,
    /// An integer is past what the format holds.
    IntTooLarge,
}

impl Rejection {
    /// The parser's error for this rejection, with the reason recorded for [`observed`].
    pub(super) fn error<E: de::Error>(self) -> E {
        let reason = self.reason();
        REASON.set(Some(reason));

        E::custom(reason)
    }

    /// The fixed description of this rejection.
    fn reason(self) -> &'static str {
        match self {
            Self::RepeatedKey => "a table key is repeated",
            Self::NullKey => "a table key is null",
            Self::IntTooLarge => "an integer is too large",
        }
    }
}

/// What `decode` returns, with the reason of a rejection it made on this thread. A `decode`
/// inside another one leaves the outer one's reason alone.
pub(super) fn observed<T>(decode: impl FnOnce() -> T) -> (T, Option<&'static str>) {
    let outer = REASON.take();
    let decoded = decode();
    let reason = REASON.replace(outer);

    (decoded, reason)
}
