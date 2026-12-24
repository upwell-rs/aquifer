//! A document that reads as null as a whole, such as an empty YAML file, adds no setting: the
//! layers below it stay. A null below a key, and any other root, still replace.

#![cfg(all(feature = "yaml", feature = "derive", feature = "serde"))]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use aquifer::sources::{File, Source, Sources};
use aquifer::{Config, ConfigManager, Reloader, Yaml};
use serde::Deserialize;
use tempfile::TempDir;

/// Every text here is a YAML document with no value, or one that spells out a null.
const EMPTY: [&str; 5] = ["", " \n\n", "# only a comment\n", "null\n", "~\n"];

#[derive(Debug, Deserialize, Config)]
struct App {
    #[config(default = "light")]
    mode: String,
}

/// Writes `text` to `dir/name` and returns the path.
fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);

    std::fs::write(&path, text).expect("write the config");

    path
}

/// A manager over the YAML files at `paths`, lowest first.
fn load(paths: &[&Path]) -> ConfigManager<Yaml> {
    let sources = paths
        .iter()
        .map(|path| Arc::new(File::new(*path, Yaml)) as Arc<dyn Source>)
        .collect();

    ConfigManager::builder()
        .formats::<Yaml>()
        .plan(Sources(sources))
        .load()
        .expect("the load succeeds")
}

fn mode(manager: &ConfigManager<Yaml>) -> String {
    manager.get("mode").expect("`mode` is set")
}

#[test]
fn an_empty_document_keeps_the_layers_below_and_above() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "base.yaml", "mode: dark\n");

    for text in EMPTY {
        let empty = write(dir.path(), "empty.yaml", text);
        let over = load(&[&base, &empty]);
        let under = load(&[&empty, &base]);

        assert_eq!(mode(&over), "dark", "{text:?}");
        assert_eq!(over.sources().len(), 2, "{text:?}");
        assert_eq!(mode(&under), "dark", "{text:?}");
    }
}

#[test]
fn an_empty_document_alone_reads_as_the_field_defaults() {
    let dir = TempDir::new().expect("create a temp dir");

    for text in EMPTY {
        let manager = load(&[&write(dir.path(), "empty.yaml", text)]);
        let app: App = manager.get_config("").expect("every field has a default");

        assert_eq!(app.mode, "light", "{text:?}");
    }
}

#[test]
fn a_null_below_a_key_and_any_other_root_still_replace() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "base.yaml", "mode: dark\n");
    let null = write(dir.path(), "null.yaml", "mode: null\n");
    let nested = load(&[&base, &null]);

    assert_eq!(
        nested
            .get::<Option<String>>("mode")
            .expect("`mode` is there"),
        None
    );

    for text in ["1\n", "- 1\n"] {
        let other = write(dir.path(), "other.yaml", text);
        let manager = load(&[&base, &other]);

        assert!(manager.get::<String>("mode").is_err(), "{text:?}");
    }
}

#[test]
fn a_file_that_becomes_empty_falls_back_on_reload() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "base.yaml", "mode: dark\n");
    let over = write(dir.path(), "over.yaml", "mode: light\n");
    let reloader = Reloader::new(load(&[&base, &over]));

    for text in EMPTY {
        write(dir.path(), "over.yaml", "mode: light\n");
        reloader.reload().expect("the reload succeeds");

        write(dir.path(), "over.yaml", text);
        reloader.reload().expect("the reload succeeds");

        assert_eq!(
            reloader.get::<String>("mode").expect("`mode` is set"),
            "dark",
            "{text:?}"
        );
    }
}

#[cfg(feature = "write")]
#[test]
fn an_empty_writable_file_stays_the_write_target() {
    let dir = TempDir::new().expect("create a temp dir");
    let base = write(dir.path(), "base.yaml", "mode: dark\n");
    let over = write(dir.path(), "over.yaml", "");
    let manager = ConfigManager::builder()
        .formats::<Yaml>()
        .source(File::new(&base, Yaml))
        .source(File::new(&over, Yaml).writable())
        .load()
        .expect("the load succeeds");
    let reloader = Reloader::new(manager);
    let mode = || reloader.get::<String>("mode").expect("`mode` is set");

    let target = reloader.write_target().expect("a write target");

    assert_eq!(target.path, over);
    assert_eq!(mode(), "dark");

    reloader
        .edit_file(|file| file.set("mode", "light"))
        .expect("the edit commits");

    assert_eq!(mode(), "light");

    reloader
        .edit_file(|file| file.remove("mode").map(drop))
        .expect("removing the only key commits");

    assert_eq!(mode(), "dark", "{:?}", std::fs::read_to_string(&over));
}

#[cfg(all(feature = "profiles", feature = "toml"))]
#[test]
fn an_empty_root_candidate_keeps_the_base_key_of_another() {
    use aquifer::{FilePattern, Files, ProfilePlan, Select, Selector, Toml};

    let dir = TempDir::new().expect("create a temp dir");
    write(dir.path(), "application.toml", "profiles = \"dev\"\n");
    write(dir.path(), "application.yaml", "");
    write(dir.path(), "application-dev.toml", "mode = \"dark\"\n");

    let pattern = FilePattern::new("{base}-{name}").expect("the template is valid");
    let plan = ProfilePlan::new(Files::new(dir.path(), "application"), pattern)
        .profiles(Select::first([Selector::BaseKey("profiles".into())]));
    let manager = ConfigManager::builder()
        .formats::<(Toml, Yaml)>()
        .plan(plan)
        .load()
        .expect("the load succeeds");

    assert_eq!(
        manager.get::<String>("mode").expect("`mode` is set"),
        "dark"
    );
}
