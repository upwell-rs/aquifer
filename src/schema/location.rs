//! Where a described config type, field or variant is declared.

use std::panic::Location;

/// A position in Rust source.
///
/// `file` is the path the compiler was given for the declaring source file, which for Cargo
/// workspace members is relative to the workspace root.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SourceLocation {
    /// The source file.
    pub file: &'static str,
    /// The 1-based line.
    pub line: u32,
    /// The 1-based column.
    pub column: u32,
}

impl Default for SourceLocation {
    fn default() -> Self {
        Self::UNKNOWN
    }
}

impl SourceLocation {
    /// The location used when none was recorded.
    pub const UNKNOWN: Self = Self {
        file: "<unknown>",
        line: 0,
        column: 0,
    };

    /// A location at `file:line:column`.
    pub const fn new(file: &'static str, line: u32, column: u32) -> Self {
        Self { file, line, column }
    }

    /// The location of the caller, through any chain of `#[track_caller]` functions.
    #[track_caller]
    pub const fn caller() -> Self {
        let location = Location::caller();

        Self::new(location.file(), location.line(), location.column())
    }
}

/// The declaration of a named Rust item: where it is written and the path that names it.
///
/// `module_path` + `item` form the canonical Rust path an IDE can resolve by symbol
/// (`my_app::http::Server`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ItemLocation {
    /// The position of the item's identifier.
    pub location: SourceLocation,
    /// The declaring module, as `module_path!()` reports it (`crate_name::module`).
    pub module_path: &'static str,
    /// The item's path within its module: `Type`, or `Type::method` for an associated item.
    pub item: &'static str,
}

impl ItemLocation {
    /// An item named `item` in `module_path`, declared at `location`.
    pub const fn new(
        location: SourceLocation,
        module_path: &'static str,
        item: &'static str,
    ) -> Self {
        Self {
            location,
            module_path,
            item,
        }
    }

    /// The canonical Rust path of the item, `module_path::item`.
    pub fn rust_path(&self) -> String {
        format!("{}::{}", self.module_path, self.item)
    }
}
