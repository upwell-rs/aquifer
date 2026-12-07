//! The comparison that verifies an edited file: does its text read back as the edit?

use crate::ConfigValue;

/// Whether `read` (the edited text, parsed by the reading format) equals `expected` (the
/// file's tree with the edits applied).
///
/// Table key order is ignored, since TOML reads a table sorted, and NaN equals NaN, since a
/// format that writes NaN reads it back as NaN. Everything else must be equal, string leaves
/// included, placeholders and all.
pub(crate) fn same_tree(read: &ConfigValue, expected: &ConfigValue) -> bool {
    match (read, expected) {
        (ConfigValue::Float(read), ConfigValue::Float(expected)) => {
            read == expected || (read.is_nan() && expected.is_nan())
        }
        (ConfigValue::Array(read), ConfigValue::Array(expected)) => {
            read.len() == expected.len()
                && read
                    .iter()
                    .zip(expected)
                    .all(|(read, expected)| same_tree(read, expected))
        }
        (ConfigValue::Table(read), ConfigValue::Table(expected)) => {
            read.len() == expected.len()
                && expected.iter().all(|(key, expected)| {
                    read.iter()
                        .find(|(other, _)| other == key)
                        .is_some_and(|(_, read)| same_tree(read, expected))
                })
        }
        _ => read == expected,
    }
}

#[cfg(test)]
mod tests;
