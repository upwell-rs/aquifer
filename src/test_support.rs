//! The tree and edit helpers the crate's tests share.

use crate::ConfigValue;
#[cfg(feature = "write")]
use crate::format::{Edits, Node};

/// The string leaf of the source text `raw`, placeholders parsed.
pub(crate) fn str(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

/// The table of `entries`, in their order.
pub(crate) fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// The segments of the dotted `path`.
#[cfg(feature = "write")]
pub(crate) fn segments(path: &str) -> Vec<&str> {
    path.split('.').collect()
}

/// Records a set of the dotted `path` to `value`, as [`FileEdit`](crate::FileEdit) does.
#[cfg(feature = "write")]
pub(crate) fn record(edits: &mut Edits, path: &str, value: &ConfigValue) {
    edits
        .set(&segments(path), &Node(value))
        .expect("the value is recorded");
}
