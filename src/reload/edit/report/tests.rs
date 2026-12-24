//! The shadowing report: which written leaves the merged tree still overrides.

use super::*;
use crate::test_support::{record, str, table};

#[test]
fn a_leaf_the_merged_tree_overrides_is_shadowed() {
    let mut edits = Edits::new();
    record(&mut edits, "appearance.mode", &str("dark"));
    record(&mut edits, "appearance.theme", &str("mocha"));
    let file = table(vec![(
        "appearance",
        table(vec![("mode", str("dark")), ("theme", str("mocha"))]),
    )]);
    let merged = table(vec![(
        "appearance",
        table(vec![("mode", str("light")), ("theme", str("mocha"))]),
    )]);

    let shadowed = Written::of(&edits, &file).shadowed(&merged);

    assert_eq!(shadowed, ["appearance.mode"]);
}

#[test]
fn a_set_table_reports_its_leaves_once_and_a_removed_set_none() {
    let mut edits = Edits::new();
    record(
        &mut edits,
        "server",
        &table(vec![("port", ConfigValue::Int(80)), ("host", str("a"))]),
    );
    record(&mut edits, "server.port", &ConfigValue::Int(81));
    record(&mut edits, "gone", &str("x"));
    edits.remove(&["gone"]);
    let file = table(vec![(
        "server",
        table(vec![("port", ConfigValue::Int(81)), ("host", str("a"))]),
    )]);
    let merged = table(vec![(
        "server",
        table(vec![
            ("port", ConfigValue::Int(9000)),
            ("host", str("b")),
            ("extra", ConfigValue::Bool(true)),
        ]),
    )]);

    let shadowed = Written::of(&edits, &file).shadowed(&merged);

    assert_eq!(shadowed, ["server.port", "server.host"]);
}

#[test]
fn nothing_is_shadowed_when_the_merged_tree_holds_the_written_values() {
    let mut edits = Edits::new();
    record(&mut edits, "ratio", &ConfigValue::Float(f64::NAN));
    record(
        &mut edits,
        "list",
        &ConfigValue::Array(vec![ConfigValue::Int(1)]),
    );
    let file = table(vec![
        ("ratio", ConfigValue::Float(f64::NAN)),
        ("list", ConfigValue::Array(vec![ConfigValue::Int(1)])),
    ]);

    let shadowed = Written::of(&edits, &file).shadowed(&file);

    assert!(shadowed.is_empty(), "{shadowed:?}");
}
