//! TOML keeps comments, key order and table styles through an edit.

use super::{Op, edited, set_error, str};
use crate::ConfigValue;
use crate::Toml;
use crate::format::RenderErrorKind;
use crate::write::WriteErrorKind;

const FILE: &str = r#"# Settings for the app.

name = "app"   # the name
port=8080

[server]
host = "localhost" # where
  tls.enabled = true
inline = { a = 1, b = "x" }

[[servers]]
url = "a"

[[servers]]
url = "b"
"#;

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
    let written = edited::<Toml>(FILE, vec![Op::Set("server.host", str("example.org"))]);

    assert_eq!(written, FILE.replace("\"localhost\"", "\"example.org\""));
}

#[test]
fn a_new_key_is_spaced_like_its_siblings() {
    let written = edited::<Toml>(FILE, vec![Op::Set("debug", ConfigValue::Bool(true))]);

    assert_eq!(
        written,
        FILE.replace("port=8080\n", "port=8080\ndebug=true\n")
    );
}

#[test]
fn a_new_table_is_a_header_table_at_the_end() {
    let written = edited::<Toml>(FILE, vec![Op::Set("logging.level.root", str("debug"))]);

    assert_eq!(
        written,
        format!("{FILE}\n[logging.level]\nroot = \"debug\"\n")
    );
}

#[test]
fn dotted_and_inline_tables_keep_their_style() {
    let written = edited::<Toml>(
        FILE,
        vec![
            Op::Set("server.tls.cert", str("c")),
            Op::Set("server.inline.c", ConfigValue::Int(2)),
        ],
    );

    assert_eq!(
        written,
        FILE.replace(
            "  tls.enabled = true\ninline = { a = 1, b = \"x\" }\n",
            "  tls.enabled = true\n  tls.cert = \"c\"\ninline = { a = 1, b = \"x\", c = 2 }\n",
        )
    );
}

#[test]
fn a_removed_key_takes_its_comments_but_not_the_ones_above_a_blank_line() {
    let written = edited::<Toml>(FILE, vec![Op::Remove("name")]);

    assert_eq!(written, FILE.replace("name = \"app\"   # the name\n", ""));
}

#[test]
fn removing_from_an_inline_table_keeps_its_spacing() {
    let written = edited::<Toml>(FILE, vec![Op::Remove("server.inline.b")]);

    assert_eq!(written, FILE.replace("{ a = 1, b = \"x\" }", "{ a = 1 }"));
}

#[test]
fn a_dotted_table_left_empty_still_reads_as_a_table() {
    let written = edited::<Toml>(FILE, vec![Op::Remove("server.tls.enabled")]);

    assert!(written.contains("[server.tls]\n"), "{written}");
}

#[test]
fn an_array_of_tables_stays_one() {
    let servers = ConfigValue::Array(vec![table(vec![("url", str("c"))])]);
    let written = edited::<Toml>(FILE, vec![Op::Set("servers", servers)]);

    assert!(
        written.ends_with("inline = { a = 1, b = \"x\" }\n\n[[servers]]\nurl = \"c\"\n"),
        "{written}"
    );
}

#[test]
fn a_replaced_table_keeps_its_header_and_place() {
    let server = table(vec![
        ("x", ConfigValue::Int(1)),
        ("sub", table(vec![("y", ConfigValue::Int(2))])),
    ]);
    let written = edited::<Toml>(FILE, vec![Op::Set("server", server)]);

    assert!(
        written.contains("port=8080\n\n[server]\nx = 1\n\n[server.sub]\ny = 2\n\n[[servers]]"),
        "{written}"
    );
}

#[test]
fn an_empty_text_is_a_new_document() {
    let written = edited::<Toml>(
        "",
        vec![
            Op::Set("logging.level.root", str("debug")),
            Op::Set("name", str("app")),
        ],
    );

    assert_eq!(
        written,
        "name = \"app\"\n\n[logging.level]\nroot = \"debug\"\n"
    );
}

#[test]
fn a_value_toml_cannot_write_is_refused_at_its_path() {
    let extra = table(vec![("inner", ConfigValue::Null)]);
    let error = set_error::<Toml>(FILE, "server.extra", &extra);

    assert!(
        matches!(
            error.kind(),
            WriteErrorKind::Render(error)
                if error.path() == "server.extra.inner" && error.kind() == RenderErrorKind::Null
        ),
        "{error:?}"
    );
}

#[test]
fn a_path_through_a_value_or_an_array_of_tables_is_not_a_table() {
    let cases = [("name.inner", "name"), ("servers.url", "servers")];

    for (path, at) in cases {
        let error = set_error::<Toml>(FILE, path, &ConfigValue::Int(1));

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
