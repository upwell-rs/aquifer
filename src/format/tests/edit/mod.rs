//! Editing: which format of a set edits a write target, and the built-in formats' rewrites.

mod dispatch;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod errors;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "sonic-rs"
))]
mod preserve;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod rewrite;

use super::{Alpha, Beta, Delta, Epsilon, Gamma, Zeta};
use crate::TemplateError;
use crate::format::{Edit, Rewrite};

/// Makes each test format edit by rewriting: its document reads as its id and writes its id.
macro_rules! rewrites {
    ($($format:ident),+) => {
        $(
            impl Edit for $format {
                type Document = Rewrite<Self>;

                fn open(text: &str) -> Result<Self::Document, TemplateError> {
                    Rewrite::open(text)
                }
            }
        )+
    };
}

rewrites!(Alpha, Beta, Gamma, Delta, Epsilon, Zeta);
