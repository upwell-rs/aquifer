//! The checks a `FileEdit` runs as each edit is recorded.

#![allow(dead_code)]

#[cfg(feature = "toml")]
mod toml;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde::de::value::{Error as ValueError, MapDeserializer};

use super::*;
use crate::format::{Decode, Document, Encode, Format, FormatError, FormatId, Nil, Rewrite, Value};
use crate::schema::config_value_schema;
use crate::test_support::{str, table};
use crate::write::apply;
use crate::{Config, Secret};

/// A format that reads any text as an empty table and writes any tree.
struct Plain;

impl Format for Plain {
    const ID: FormatId = FormatId::new("plain");
    const EXTENSIONS: &'static [&'static str] = &["plain"];
}

impl<T: DeserializeOwned> Decode<T> for Plain {
    fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
        let empty = std::iter::empty::<(&str, &str)>();

        T::deserialize(MapDeserializer::<_, ValueError>::new(empty))
            .map_err(|_| FormatError::data(Self::ID))
    }
}

impl Encode<Value> for Plain {
    fn encode(_value: &Value) -> Result<Vec<u8>, FormatError> {
        Ok(Vec::new())
    }
}

impl crate::format::Edit for Plain {
    type Document = Rewrite<Self, Self>;

    fn open(text: &str) -> Result<Self::Document, FormatError> {
        Rewrite::open(text)
    }
}

/// A format whose document lists the edits replayed onto it, so a test sees what was recorded.
struct Log;

impl Format for Log {
    const ID: FormatId = FormatId::new("log");
}

/// The document of [`Log`]: one line for each edit replayed.
struct Logged(String);

impl Document for Logged {
    fn set(&mut self, path: &[&str], _value: &Value) -> Result<(), FormatError> {
        self.0.push_str(&format!("set {}\n", path.join(".")));

        Ok(())
    }

    fn remove(&mut self, path: &[&str]) -> Result<bool, FormatError> {
        self.0.push_str(&format!("remove {}\n", path.join(".")));

        Ok(true)
    }

    fn finish(self) -> Result<String, FormatError> {
        Ok(self.0)
    }
}

impl crate::format::Edit for Log {
    type Document = Logged;

    fn open(_text: &str) -> Result<Self::Document, FormatError> {
        Ok(Logged(String::new()))
    }
}

/// The edits `edits` records, in order.
fn recorded(edits: &Edits) -> String {
    edits.apply::<Log>("").expect("a log takes every edit")
}

#[derive(Deserialize, Config)]
struct Credentials {
    user: String,
    password: Secret<String>,
}

#[derive(Deserialize, Config)]
struct Extra {
    api_key: Secret<String>,
}

#[derive(Deserialize, Config)]
struct App {
    db: Credentials,
    servers: std::collections::HashMap<String, Credentials>,
    #[serde(flatten)]
    extra: Extra,
}

/// The file every check runs against.
fn file_tree() -> ConfigValue {
    table(vec![
        ("port", ConfigValue::Int(8080)),
        ("list", ConfigValue::Array(vec![ConfigValue::Int(1)])),
        ("theme", str("${THEME:light}")),
        (
            "paths",
            table(vec![("home", str("${HOME}/themes")), ("plain", str("p"))]),
        ),
        (
            "app",
            table(vec![(
                "db",
                table(vec![("user", str("app")), ("password", str("hunter2"))]),
            )]),
        ),
    ])
}

fn target() -> WriteTarget {
    WriteTarget::new("config.plain", Plain::ID)
}

fn kind(result: Result<impl std::fmt::Debug, WriteError>) -> WriteErrorKind {
    result.expect_err("the edit is refused").into_kind()
}

#[test]
fn a_path_outside_the_property_syntax_is_refused() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);

    for path in ["", ".a", "a.", "a..b", "a b", "a.b/c", "thème"] {
        assert!(
            matches!(kind(edit.set(path, "x")), WriteErrorKind::InvalidPath { path: p } if p == path),
            "set {path:?}"
        );
        assert!(
            matches!(
                kind(edit.set_value(path, str("x"))),
                WriteErrorKind::InvalidPath { .. }
            ),
            "set_value {path:?}"
        );
        assert!(
            matches!(kind(edit.remove(path)), WriteErrorKind::InvalidPath { .. }),
            "remove {path:?}"
        );
    }
}

#[test]
fn a_path_through_a_non_table_names_the_first_non_table_ancestor() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);
    let cases = [
        ("port.inner", "port"),
        ("port.inner.deeper", "port"),
        ("list.first", "list"),
        ("paths.plain.x.y", "paths.plain"),
    ];

    for (path, ancestor) in cases {
        assert!(
            matches!(
                kind(edit.set(path, &1)),
                WriteErrorKind::NotATable { path: p, at } if p == path && at == ancestor
            ),
            "{path}"
        );
    }

    assert!(
        !edit
            .remove("port.inner")
            .expect("a path through a scalar is absent")
    );
}

#[test]
fn a_secret_is_never_set_but_may_be_removed() {
    let target = target();
    let schema = config_value_schema::<App>();
    let secrets = SecretPaths::of([("app", &schema)]);
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);
    let refused = [
        ("app.db.password", str("x")),
        ("app.servers.eu.password.below", str("x")),
        ("app.db", table(vec![("password", str("x"))])),
        ("app.servers.eu.password", str("x")),
        ("app.api_key", str("x")),
    ];

    for (path, value) in refused {
        assert!(
            matches!(kind(edit.set_value(path, value)), WriteErrorKind::Secret { path: p } if p == path),
            "{path}"
        );
    }

    edit.set("app.db", &table_of_user("ops"))
        .expect("a table without the secret is written");
    edit.set("app.servers.eu.user", "ops")
        .expect("a sibling of a secret is written");

    assert!(edit.remove("app.db.password").is_ok());
}

/// `{ user = <user> }`, through the serializer.
fn table_of_user(user: &str) -> std::collections::BTreeMap<&'static str, String> {
    std::collections::BTreeMap::from([("user", user.to_string())])
}

#[test]
fn a_template_is_kept_unless_the_edit_opts_to_replace_it() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);

    assert!(matches!(
        kind(edit.set("theme", "dark")),
        WriteErrorKind::Templated { path } if path == "theme"
    ));
    assert!(matches!(
        kind(edit.set_value("paths", table(vec![("plain", str("q"))]))),
        WriteErrorKind::Templated { path } if path == "paths.home"
    ));

    edit.set_value("theme", str("${THEME:light}"))
        .expect("writing the same template replaces nothing");
    edit.set_value(
        "paths",
        table(vec![("home", str("${HOME}/themes")), ("plain", str("q"))]),
    )
    .expect("a table keeping its template replaces nothing");
    edit.replace_templates()
        .set("theme", "dark")
        .expect("templates may be replaced");

    assert_eq!(
        edit.get("theme"),
        Some(&ConfigValue::Str(crate::ConfigStr::literal("dark")))
    );
}

#[test]
fn get_reads_the_file_with_the_edits_so_far() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);

    edit.set("server.http.port", &9090)
        .expect("tables are created");

    assert!(edit.remove("port").expect("the file holds port"));
    assert!(!edit.remove("port").expect("port is already removed"));
    assert_eq!(edit.get("server.http.port"), Some(&ConfigValue::Int(9090)));
    assert_eq!(edit.get("port"), None);
    assert_eq!(edit.get("app.db.user"), Some(&str("app")));
    assert_eq!(edit.target(), &target);

    let (edits, expected) = edit.into_parts();
    let mut file = file_tree();

    tree::set(
        &mut file,
        &["server", "http", "port"],
        ConfigValue::Int(9090),
    )
    .expect("a table path");
    tree::remove(&mut file, &["port"]);

    assert_eq!(expected, file);
    assert_eq!(recorded(&edits), "set server.http.port\nremove port\n");
}

#[test]
fn a_value_serde_cannot_write_is_refused_without_its_message() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);

    let error = edit
        .set("big", &u128::MAX)
        .expect_err("u128::MAX is past i128");

    assert!(matches!(error.kind(), WriteErrorKind::Serialize { path } if path == "big"));
    assert_eq!(error.to_string(), "cannot serialize the value for 'big'");
}

/// Recording a repeated key would keep only its last value, so the set refuses it, wherever in
/// the value it is.
#[test]
fn a_value_that_repeats_a_key_is_refused_at_the_key_and_not_recorded() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Plain>);
    let repeated = || table(vec![("k", str("hunter2")), ("k", str("hunter3"))]);
    let cases = [
        (repeated(), "new.k"),
        (table(vec![("a", repeated())]), "new.a.k"),
        (ConfigValue::Array(vec![str("x"), repeated()]), "new[1].k"),
    ];

    for (value, at) in cases {
        let error = edit
            .set_value("new", value)
            .expect_err("a table holds each key once");
        let shown = format!("{error} {error:?}");

        assert!(!shown.contains("hunter"), "{shown}");
        assert!(
            matches!(
                error.kind(),
                WriteErrorKind::Edit(error)
                    if error.path() == Some(at)
                        && error.format() == Plain::ID
                        && error.reason() == Some("the table repeats this key")
            ),
            "{shown}"
        );
    }

    edit.set_value(
        "new",
        table(vec![
            ("a", table(vec![("k", str("1"))])),
            ("b", table(vec![("k", str("2"))])),
        ]),
    )
    .expect("two tables may hold the same key");

    let (edits, _) = edit.into_parts();

    assert_eq!(edits.set_paths().count(), 1);
}

#[test]
fn a_target_whose_format_is_not_in_the_set_is_refused() {
    let target = target();
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "", file_tree(), &secrets, apply::<Nil>);

    assert!(matches!(
        kind(edit.set("a", "x")),
        WriteErrorKind::NotInSet { format, .. } if format == Plain::ID
    ));
    assert_eq!(edit.get("a"), None);
}

#[cfg(feature = "json")]
#[test]
fn nan_is_refused_in_json() {
    let target = WriteTarget::new("config.json", crate::Json::ID);
    let secrets = SecretPaths::default();
    let mut edit = FileEdit::new(&target, "{}", file_tree(), &secrets, apply::<crate::Json>);

    assert!(matches!(
        kind(edit.set("ratio", &f64::NAN)),
        WriteErrorKind::Edit(error)
            if error.path() == Some("ratio")
                && error.reason() == Some("the format cannot write a non-finite float")
    ));
}
