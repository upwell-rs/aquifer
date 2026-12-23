//! The span-preserving RON editor: a lexer for RON's tokens, a structural pass that finds the
//! value at a path as `parse::<Ron>` reads it, and splices of the text that keep every comment
//! and every untouched byte.

mod document;
mod lex;
mod locate;
mod remove;
mod set;
mod splice;

pub use document::RonDocument;

#[cfg(test)]
mod tests;
