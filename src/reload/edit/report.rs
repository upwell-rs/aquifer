//! What an edit did, and which of the leaves it wrote a layer above the file still overrides.

use crate::format::Edits;
use crate::sources::WriteTarget;
use crate::write::same_tree;
use crate::{ConfigValue, ReloadSummary};

/// What an edit did.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WriteReport {
    /// The file written.
    pub target: WriteTarget,
    /// Whether the file was created.
    pub created: bool,
    /// Whether the file was written. An edit that leaves the file's settings as they were
    /// writes and reloads nothing.
    pub written: bool,
    /// The reload that published the edit, or the committed generation, unchanged, when
    /// nothing was written.
    pub reload: ReloadSummary,
    /// The leaves the edit set, as dotted paths, whose merged value is still not the written
    /// one, because a layer above the file (an environment variable, an overlay, a profile
    /// file) overrides them.
    pub shadowed: Vec<String>,
}

/// Every leaf an edit set, with the value the file holds there after it: a scalar, an array
/// (written whole), or a leaf of a table the edit set. A leaf a later remove of the same edit
/// took out again is not one.
pub(super) struct Written(Vec<(String, ConfigValue)>);

impl Written {
    /// The leaves `edits` set, with their values in `file`, the file's tree after the edit.
    pub(super) fn of(edits: &Edits, file: &ConfigValue) -> Self {
        let mut leaves = Vec::new();

        for segments in edits.set_paths() {
            let path = segments.join(".");

            if let Some(node) = file.get_path(&path) {
                collect(path, node, &mut leaves);
            }
        }

        let mut written: Vec<(String, ConfigValue)> = Vec::with_capacity(leaves.len());

        for leaf in leaves {
            if !written.iter().any(|(path, _)| *path == leaf.0) {
                written.push(leaf);
            }
        }

        Self(written)
    }

    /// The written leaves whose node in the merged `root` is not the written value, in the
    /// order they were set.
    pub(super) fn shadowed(&self, root: &ConfigValue) -> Vec<String> {
        self.0
            .iter()
            .filter(|(path, value)| {
                !root
                    .get_path(path)
                    .is_some_and(|merged| same_tree(merged, value))
            })
            .map(|(path, _)| path.clone())
            .collect()
    }
}

/// Pushes every leaf of `node`, at `path`, onto `leaves`. An empty table has none.
fn collect(path: String, node: &ConfigValue, leaves: &mut Vec<(String, ConfigValue)>) {
    let ConfigValue::Table(entries) = node else {
        leaves.push((path, node.clone()));

        return;
    };

    for (key, item) in entries {
        collect(format!("{path}.{key}"), item, leaves);
    }
}

#[cfg(test)]
mod tests;
