//! The shadowing report: which written leaves the merged tree still overrides.

use super::*;

fn string(text: &str) -> ConfigValue {
    ConfigValue::parsed_str(text).expect("a plain string parses")
}

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

#[test]
fn a_leaf_the_merged_tree_overrides_is_shadowed() {
    let mut edits = Edits::new("config.toml");
    edits.set("appearance.mode", string("dark"));
    edits.set("appearance.theme", string("mocha"));
    let file = table(vec![(
        "appearance",
        table(vec![("mode", string("dark")), ("theme", string("mocha"))]),
    )]);
    let merged = table(vec![(
        "appearance",
        table(vec![("mode", string("light")), ("theme", string("mocha"))]),
    )]);

    let shadowed = Written::of(&edits, &file).shadowed(&merged);

    assert_eq!(shadowed, ["appearance.mode"]);
}

#[test]
fn a_set_table_reports_its_leaves_once_and_a_removed_set_none() {
    let mut edits = Edits::new("config.toml");
    edits.set(
        "server",
        table(vec![("port", ConfigValue::Int(80)), ("host", string("a"))]),
    );
    edits.set("server.port", ConfigValue::Int(81));
    edits.set("gone", string("x"));
    edits.remove("gone");
    let file = table(vec![(
        "server",
        table(vec![("port", ConfigValue::Int(81)), ("host", string("a"))]),
    )]);
    let merged = table(vec![(
        "server",
        table(vec![
            ("port", ConfigValue::Int(9000)),
            ("host", string("b")),
            ("extra", ConfigValue::Bool(true)),
        ]),
    )]);

    let shadowed = Written::of(&edits, &file).shadowed(&merged);

    assert_eq!(shadowed, ["server.port", "server.host"]);
}

#[test]
fn nothing_is_shadowed_when_the_merged_tree_holds_the_written_values() {
    let mut edits = Edits::new("config.toml");
    edits.set("ratio", ConfigValue::Float(f64::NAN));
    edits.set("list", ConfigValue::Array(vec![ConfigValue::Int(1)]));
    let file = table(vec![
        ("ratio", ConfigValue::Float(f64::NAN)),
        ("list", ConfigValue::Array(vec![ConfigValue::Int(1)])),
    ]);

    let shadowed = Written::of(&edits, &file).shadowed(&file);

    assert!(shadowed.is_empty(), "{shadowed:?}");
}
