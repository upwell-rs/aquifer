//! Each built-in format edits its documents: the edited text reads back as the file's tree with
//! the edits applied, and nothing else.

use super::*;
use crate::format::{ConfigFormats, Render, parse};
use crate::write::{same_tree, tree};

fn str(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// The file before the edit.
fn file() -> ConfigValue {
    table(vec![
        ("name", str("app")),
        ("theme", str("${THEME:light}")),
        (
            "server",
            table(vec![
                ("host", str("localhost")),
                ("port", ConfigValue::Int(8080)),
                ("tls", table(vec![("cert", str("c")), ("key", str("k"))])),
            ]),
        ),
        (
            "hosts",
            ConfigValue::Array(vec![str("a"), str("$${literal}")]),
        ),
    ])
}

/// Asserts that setting `sets` and removing `removes` in `text`, which reads as `before`, gives
/// a text that reads as `before` with the same changes.
fn assert_edits<F: Edit + ConfigFormats>(
    text: &str,
    before: ConfigValue,
    sets: Vec<(&str, ConfigValue)>,
    removes: &[&str],
) {
    let mut edits = Edits::new();
    let mut expected = before;

    for (path, value) in sets {
        let segments: Vec<&str> = path.split('.').collect();

        edits
            .set(&segments, &Node(&value))
            .expect("the value is recorded");
        tree::set(&mut expected, &segments, value).expect("a table path");
    }

    for path in removes {
        let segments: Vec<&str> = path.split('.').collect();

        edits.remove(&segments);
        assert!(tree::remove(&mut expected, &segments), "{path} is there");
    }

    let written =
        apply::<F>(&WriteTarget::new("config", F::ID), text, &edits).expect("the edit applies");
    let read = parse::<F>(&written).expect("the edited text reads back");

    assert!(
        same_tree(&read, &expected),
        "{}: {written}\nread {read:?}",
        F::ID
    );
}

fn assert_format<F: Edit + Render + ConfigFormats>() {
    let text = F::render(&file()).expect("the format writes the file");
    let empty = || ConfigValue::Table(Vec::new());
    let sets = || {
        vec![
            ("server.port", ConfigValue::Int(9090)),
            ("server.http", ConfigValue::Bool(true)),
            ("logging.level.root", str("debug")),
            ("home", str("${HOME}/themes")),
            ("price", str("$$5 $${HOME}")),
        ]
    };

    assert_edits::<F>(&text, file(), sets(), &["name", "server.tls.key"]);
    assert_edits::<F>(" \n", empty(), sets(), &[]);
    assert_edits::<F>(&text, file(), vec![], &["server"]);
    assert_edits::<F>(
        &text,
        file(),
        vec![("server", table(vec![("host", str("h"))]))],
        &[],
    );
    assert_edits::<F>(
        &text,
        file(),
        vec![("server.tls", table(vec![("ca", str("a"))]))],
        &[],
    );
}

#[cfg(feature = "toml")]
#[test]
fn toml_edits_its_documents() {
    assert_format::<crate::Toml>();
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_edits_its_documents() {
    assert_format::<crate::Yaml>();
}

#[cfg(feature = "json")]
#[test]
fn json_edits_its_documents() {
    assert_format::<crate::Json>();
}

#[cfg(feature = "sonic-rs")]
#[test]
fn sonic_json_edits_its_documents() {
    assert_format::<crate::SonicJson>();
}

#[cfg(feature = "json5")]
#[test]
fn json5_edits_its_documents() {
    assert_format::<crate::Json5>();
}

#[cfg(feature = "ron")]
#[test]
fn ron_edits_its_documents() {
    assert_format::<crate::Ron>();
}
