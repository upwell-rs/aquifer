//! A format set converted to a runtime value.

use std::sync::Arc;

use super::{AnyFormat, Enabled, FormatSet};

/// A format set converted to a value: what searches use at runtime.
///
/// It lists every extension its formats claim, each once, in search order: the set's order,
/// then each format's [`EXTENSIONS`](super::Format::EXTENSIONS) order. An earlier format wins
/// an extension or an id that a later one also claims.
#[derive(Clone, Debug)]
pub struct Formats {
    /// Every claimed extension with its first claimant, in search order.
    extensions: Arc<[(&'static str, AnyFormat)]>,
}

impl Formats {
    /// The formats of `S`, in order. A later entry with an id already present is dropped.
    pub fn of<S: FormatSet>() -> Self {
        let mut seen = Vec::with_capacity(S::LEN);
        let mut extensions = Vec::new();

        for index in 0..S::LEN {
            let format = S::format(index);

            if seen.contains(&format.id()) {
                continue;
            }

            seen.push(format.id());
            claim_extensions(&mut extensions, format);
        }

        Self {
            extensions: extensions.into(),
        }
    }

    /// The [`Enabled`] formats.
    pub fn enabled() -> Self {
        Self::of::<Enabled>()
    }

    /// The first format that claims `extension` (without the dot; matched exactly).
    pub fn for_extension(&self, extension: &str) -> Option<AnyFormat> {
        self.extensions
            .iter()
            .find(|(claimed, _)| *claimed == extension)
            .map(|(_, format)| *format)
    }

    /// `(extension, format)` pairs in search order, each extension once (its first claimant).
    pub fn extensions(&self) -> impl Iterator<Item = (&'static str, AnyFormat)> + '_ {
        self.extensions.iter().copied()
    }
}

/// Adds every extension of `format` that no earlier format claimed.
fn claim_extensions(extensions: &mut Vec<(&'static str, AnyFormat)>, format: AnyFormat) {
    for &extension in format.extensions() {
        if !extensions.iter().any(|(claimed, _)| *claimed == extension) {
            extensions.push((extension, format));
        }
    }
}
