//! The open format identifier.

use std::fmt;

/// An open format identifier, such as `"toml"`. Third-party formats define their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FormatId(&'static str);

impl FormatId {
    /// The identifier named `name`.
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// The identifier's name.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
