//! Each built-in format, behind its feature, edits its documents, in place or by rewriting them
//! whole: the edited text reads back as the file's tree with the edits applied, and nothing else.

use crate::ConfigValue;
use crate::format::{ConfigFormats, Edit, EditSet, Edits, Render, parse, surgery};
use crate::write::{WriteErrorKind, same_tree};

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
            ]),
        ),
        (
            "hosts",
            ConfigValue::Array(vec![str("a"), str("$${literal}")]),
        ),
    ])
}

/// Sets an existing key, adds a key and a nested table, and removes a key, recording each in
/// `edits` and applying it to `tree`.
fn edit(edits: &mut Edits, tree: &mut ConfigValue) {
    let sets = [
        ("server.port", ConfigValue::Int(9090)),
        ("server.tls", ConfigValue::Bool(true)),
        ("logging.level.root", str("debug")),
    ];

    for (path, value) in sets {
        let segments: Vec<&str> = path.split('.').collect();

        surgery::set(tree, &segments, value.clone()).expect("a table path");
        edits.set(path, value);
    }

    surgery::remove(tree, &["name"]);
    edits.remove("name");
}

fn assert_rewrites<F: Edit + Render + ConfigFormats>() {
    let text = F::render(&file()).expect("the format writes the file");
    let mut edits = Edits::new("config");
    let mut expected = file();

    edit(&mut edits, &mut expected);

    let written = F::edit(F::ID, &text, &edits)
        .expect("the format is in its own set")
        .expect("the edit applies");
    let read = parse::<F>(&written).expect("the edited text reads back");

    assert!(
        same_tree(&read, &expected),
        "{}: {written}\nread {read:?}",
        F::ID
    );
}

fn assert_creates<F: Edit + Render + ConfigFormats>() {
    let mut edits = Edits::new("config");
    let mut expected = ConfigValue::Table(Vec::new());

    edit(&mut edits, &mut expected);

    let written = F::edit(F::ID, " \n", &edits)
        .expect("the format is in its own set")
        .expect("an empty text is a new document");
    let read = parse::<F>(&written).expect("the new document reads back");

    assert!(same_tree(&read, &expected), "{}: {written}", F::ID);
}

fn assert_refuses_a_path_through_a_scalar<F: Edit + Render + ConfigFormats>() {
    let text = F::render(&file()).expect("the format writes the file");
    let mut edits = Edits::new("config");

    edits.set("server.port.inner", ConfigValue::Int(1));

    let error = F::edit(F::ID, &text, &edits)
        .expect("the format is in its own set")
        .expect_err("a scalar is not a table");

    assert!(
        matches!(
            error.kind(),
            WriteErrorKind::NotATable { path, at }
                if path == "server.port.inner" && at == "server.port"
        ),
        "{}: {error:?}",
        F::ID
    );
}

fn assert_format<F: Edit + Render + ConfigFormats>() {
    assert_rewrites::<F>();
    assert_creates::<F>();
    assert_refuses_a_path_through_a_scalar::<F>();
}

#[cfg(feature = "toml")]
#[test]
fn toml_rewrites_its_documents() {
    assert_format::<crate::Toml>();
}

#[cfg(feature = "toml")]
#[test]
fn a_document_that_does_not_parse_names_its_file() {
    let edits = Edits::new("config.toml");

    let error = crate::Toml::edit(
        <crate::Toml as crate::format::Format>::ID,
        "= broken",
        &edits,
    )
    .expect("TOML is in its own set")
    .expect_err("the text is not TOML");

    assert!(matches!(
        error.kind(),
        WriteErrorKind::Parse { path, .. } if path.ends_with("config.toml")
    ));
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_rewrites_its_documents() {
    assert_format::<crate::Yaml>();
}

#[cfg(feature = "json")]
#[test]
fn json_rewrites_its_documents() {
    assert_format::<crate::Json>();
}

#[cfg(feature = "sonic-rs")]
#[test]
fn sonic_json_rewrites_its_documents() {
    assert_format::<crate::SonicJson>();
}

#[cfg(feature = "json5")]
#[test]
fn json5_rewrites_its_documents() {
    assert_format::<crate::Json5>();
}

#[cfg(feature = "ron")]
#[test]
fn ron_rewrites_its_documents() {
    assert_format::<crate::Ron>();
}
