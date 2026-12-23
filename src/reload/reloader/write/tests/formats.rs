//! An edit through the reloader in each built-in format: only what it names changes, comments
//! stay, strings keep their escapes, and a table set over a larger one drops the keys that are
//! gone.

use std::collections::BTreeMap;

use tempfile::TempDir;

use crate::format::{ConfigFormats, EditSet, Format};
use crate::sources::File;
use crate::sources::tests::write;
use crate::write::WriteErrorKind;
use crate::{ConfigManager, Reloader};

/// A file of the format `F` holding `text`, and a reloader that may write it.
fn reloader<F: Format + EditSet + ConfigFormats>(
    dir: &TempDir,
    format: F,
    text: &str,
) -> Reloader<F> {
    let path = write(dir.path(), "config", text);
    let manager = ConfigManager::builder()
        .formats::<F>()
        .source(File::new(path, format).writable())
        .load()
        .expect("the load succeeds");

    Reloader::new(manager)
}

/// Edits `text` in the format `F` and checks what the file then holds. `text` has a comment
/// (`comment`, when the format has them), a string `name`, a template `theme` and a table
/// `server` of `host`, `port` and the table `tls` of `cert` and `key`.
fn assert_format<F: Format + EditSet + ConfigFormats + Copy>(
    format: F,
    text: &str,
    comment: Option<&str>,
) {
    assert_empty_strings(format, text);

    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("config");
    let reloader = reloader(&dir, format, text);
    let server = BTreeMap::from([("host", "new")]);

    reloader
        .edit_file(|file| {
            file.set("name", "${HOME} costs $5")?;
            file.set("server", &server)
        })
        .expect("the edit commits");

    let written = std::fs::read_to_string(&path).expect("read the file");
    let get = |path: &str| reloader.get::<String>(path).ok();

    assert_eq!(
        get("name").as_deref(),
        Some("${HOME} costs $5"),
        "{written}"
    );
    assert_eq!(get("theme").as_deref(), Some("light"), "{written}");
    assert!(written.contains("${THEME:light}"), "{written}");
    assert_eq!(
        reloader
            .get::<BTreeMap<String, String>>("server")
            .expect("the server is a flat table now"),
        BTreeMap::from([("host".to_string(), "new".to_string())]),
        "{written}"
    );

    if let Some(comment) = comment {
        assert!(written.contains(comment), "{written}");
    }

    std::fs::write(&path, "\u{1}hunter2 = [(\"").expect("break the file");

    let error = reloader
        .edit_file(|file| file.set("name", "x"))
        .expect_err("the file does not parse");
    let shown = format!("{error} {error:?}");

    assert!(
        matches!(error.kind(), WriteErrorKind::Parse { path: named, .. } if *named == path),
        "{shown}"
    );
    assert!(shown.contains("config"), "{shown}");
    assert!(!shown.contains("hunter2"), "{shown}");
}

/// Sets empty strings in `text` (as [`assert_format`] takes it): over a value, as a new key,
/// inside a table and inside an array, each in an edit of its own.
fn assert_empty_strings<F: Format + EditSet + ConfigFormats + Copy>(format: F, text: &str) {
    let dir = TempDir::new().expect("create a temp dir");
    let path = dir.path().join("config");
    let reloader = reloader(&dir, format, text);
    let server = BTreeMap::from([("host", "")]);
    let list = ["", "b", ""];

    for key in ["name", "added"] {
        reloader
            .edit_file(|file| file.set(key, ""))
            .expect("the empty string commits");
    }

    reloader
        .edit_file(|file| file.set("server", &server))
        .expect("the table commits");
    reloader
        .edit_file(|file| file.set("list", &list))
        .expect("the array commits");

    let written = std::fs::read_to_string(&path).expect("read the file");

    for key in ["name", "added", "server.host"] {
        assert_eq!(
            reloader.get::<String>(key).ok().as_deref(),
            Some(""),
            "{key}: {written}"
        );
    }

    assert_eq!(
        reloader
            .get::<Vec<String>>("list")
            .expect("the list is set"),
        list,
        "{written}"
    );
}

/// The document of every JSON format, with no comment.
#[cfg(any(feature = "json", feature = "sonic-rs"))]
const JSON: &str = r#"{
  "name": "app",
  "theme": "${THEME:light}",
  "server": {"host": "h", "port": 1, "tls": {"cert": "c", "key": "k"}}
}
"#;

#[cfg(feature = "toml")]
#[test]
fn a_toml_file_is_edited_in_place() {
    assert_format(
        crate::Toml,
        "# Settings\nname = \"app\"\ntheme = \"${THEME:light}\"\n\n[server]\nhost = \"h\"\nport = 1\n\n[server.tls]\ncert = \"c\"\nkey = \"k\"\n",
        Some("# Settings"),
    );
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_file_is_edited_in_place() {
    assert_format(
        crate::Yaml,
        "# Settings\nname: app\ntheme: \"${THEME:light}\"\nserver:\n  host: h\n  port: 1\n  tls:\n    cert: c\n    key: k\n",
        Some("# Settings"),
    );
}

#[cfg(feature = "json")]
#[test]
fn a_json_file_is_edited_in_place() {
    assert_format(crate::Json, JSON, None);
}

#[cfg(feature = "sonic-rs")]
#[test]
fn a_sonic_json_file_is_edited_in_place() {
    assert_format(crate::SonicJson, JSON, None);
}

#[cfg(feature = "json5")]
#[test]
fn a_json5_file_is_edited_in_place() {
    assert_format(
        crate::Json5,
        "// Settings\n{\n  name: 'app',\n  theme: '${THEME:light}',\n  server: {host: 'h', port: 1, tls: {cert: 'c', key: 'k'}},\n}\n",
        Some("// Settings"),
    );
}

#[cfg(feature = "ron")]
#[test]
fn a_ron_file_is_edited_in_place() {
    assert_format(
        crate::Ron,
        "// Settings\n(\n    name: \"app\",\n    theme: \"${THEME:light}\",\n    server: (host: \"h\", port: 1, tls: (cert: \"c\", key: \"k\")),\n)\n",
        Some("// Settings"),
    );
}
