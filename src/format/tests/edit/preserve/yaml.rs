//! YAML keeps comments, key order and mapping styles through an edit.

use super::{Op, edited, set_error, str};
use crate::ConfigValue;
use crate::Yaml;
use crate::write::WriteErrorKind;

const FILE: &str = "# Settings for the app.

name: app # the name
port: 8080

server:
  host: localhost # where
  flow: {a: 1, b: x}
hosts:
  - a
  - b
";

const ANCHORED: &str = "base: &b
  x: 1
other: *b
leaf: &l 1
use: *l
keep:
  inner: &i {z: 1}
  plain: 2
";

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

#[test]
fn setting_a_key_changes_only_its_value() {
    let written = edited::<Yaml>(FILE, vec![Op::Set("server.host", str("example.org"))]);

    assert_eq!(
        written,
        FILE.replace("host: localhost", "host: example.org")
    );
}

#[test]
fn new_keys_go_last_in_block_style() {
    let written = edited::<Yaml>(
        FILE,
        vec![
            Op::Set("debug", ConfigValue::Bool(true)),
            Op::Set("logging.level.root", str("debug")),
            Op::Set("server.tls", str("multi\nline")),
        ],
    );

    assert_eq!(
        written,
        FILE.replace(
            "  flow: {a: 1, b: x}\n",
            "  flow: {a: 1, b: x}\n  tls: |-\n    multi\n    line\n",
        ) + "debug: true\nlogging:\n  level:\n    root: debug\n"
    );
}

#[test]
fn a_flow_mapping_stays_flow_and_strings_are_quoted_as_render_quotes_them() {
    let nested = table(vec![("e", ConfigValue::Float(f64::INFINITY))]);
    let written = edited::<Yaml>(
        FILE,
        vec![
            Op::Set("server.flow.c", str("true")),
            Op::Set("server.flow.d", nested),
        ],
    );

    assert_eq!(
        written,
        FILE.replace("{a: 1, b: x}", "{a: 1, b: x, c: 'true', d: {e: .inf}}")
    );
}

#[test]
fn a_removed_key_takes_its_line_and_comment() {
    let written = edited::<Yaml>(
        FILE,
        vec![
            Op::Remove("name"),
            Op::Remove("server.flow.b"),
            Op::Remove("hosts"),
        ],
    );

    assert_eq!(
        written,
        "# Settings for the app.\n\nport: 8080\n\nserver:\n  host: localhost # where\n  flow: {a: 1}\n"
    );
}

#[test]
fn an_empty_text_is_a_new_mapping() {
    let written = edited::<Yaml>(
        "",
        vec![
            Op::Set("logging.level.root", str("debug")),
            Op::Set("name", str("app")),
        ],
    );

    assert_eq!(written, "logging:\n  level:\n    root: debug\nname: app\n");
}

#[test]
fn an_edit_that_would_change_what_an_alias_reads_is_refused() {
    let cases = [
        (
            "base.y",
            "a table on the path holds an anchor an alias may read",
        ),
        ("other.y", "the path runs through an alias"),
        ("leaf", "the value holds an anchor an alias may read"),
        (
            "keep.inner.z",
            "a table on the path holds an anchor an alias may read",
        ),
    ];

    for (path, expected) in cases {
        let error = set_error::<Yaml>(ANCHORED, path, &ConfigValue::Int(5));

        assert!(
            matches!(
                error.kind(),
                WriteErrorKind::Shape { path: named, reason } if named == path && *reason == expected
            ),
            "{path}: {error:?}"
        );
    }
}

#[test]
fn a_key_beside_an_anchor_is_edited_in_place() {
    let written = edited::<Yaml>(ANCHORED, vec![Op::Set("keep.plain", ConfigValue::Int(5))]);

    assert_eq!(written, ANCHORED.replace("plain: 2", "plain: 5"));
}

#[test]
fn removing_an_anchored_value_is_refused() {
    let segments = ["leaf"];
    let mut document = <Yaml as crate::format::Edit>::open(ANCHORED).expect("valid YAML");
    let error = crate::format::Document::remove(&mut document, &segments)
        .expect_err("an alias reads the value");

    assert!(
        matches!(error.kind(), WriteErrorKind::Shape { .. }),
        "{error:?}"
    );
}

#[test]
fn a_path_through_a_scalar_or_a_sequence_is_not_a_table() {
    let cases = [("name.inner", "name"), ("hosts.first", "hosts")];

    for (path, at) in cases {
        let error = set_error::<Yaml>(FILE, path, &ConfigValue::Int(1));

        assert!(
            matches!(
                error.kind(),
                WriteErrorKind::NotATable { path: named, at: found }
                    if named == path && found == at
            ),
            "{path}: {error:?}"
        );
    }
}
