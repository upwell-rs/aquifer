//! `#[config(nested)]`: a parent's spec fills its nested sections' defaults, through `Arc`,
//! `Box` and `Option`. The derive comes from `aquifer-macros` (a dev-dependency) so the core
//! cases run in every feature combination with `serde`, which the derived `Codec` reads
//! through; the `ConfigManager` cases need a format.

#![cfg(feature = "serde")]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use aquifer::Config as _;
use aquifer::{ConfigValue, DefaultSpec, FieldDefault, MapResolver, ResolverChain, decode};
use aquifer_macros::Config;
use serde::{Deserialize, Deserializer};

#[derive(Debug, PartialEq, Deserialize, Config)]
struct DatabaseConfig {
    #[config(default = "${@data}/app.db")]
    path: PathBuf,
    #[config(default = "4")]
    pool: u16,
}

#[derive(Debug, PartialEq, Deserialize, Config)]
struct SyncConfig {
    interval_secs: Option<u32>,
    peer: Option<String>,
}

#[derive(Debug, Deserialize, Config)]
struct AppConfig {
    #[serde(deserialize_with = "arc")]
    #[config(nested)]
    database: Arc<DatabaseConfig>,
    #[config(nested)]
    sync: Box<SyncConfig>,
    #[serde(default, deserialize_with = "optional_arc")]
    #[config(nested)]
    replica: Option<Arc<DatabaseConfig>>,
    #[config(nested)]
    cache: Option<DatabaseConfig>,
}

#[derive(Debug, Deserialize, Config)]
#[serde(rename_all = "kebab-case")]
struct Renamed {
    #[config(nested)]
    read_replica: DatabaseConfig,
    #[serde(rename = "db")]
    #[config(nested)]
    primary: DatabaseConfig,
}

#[derive(Debug, PartialEq, Deserialize, Config)]
enum Storage {
    Sqlite {
        #[config(nested)]
        database: DatabaseConfig,
    },
    #[config(default)]
    Memory,
}

/// `Arc<T>` needs serde's `rc` feature, which an application enables; the tests stay off it.
fn arc<'de, D: Deserializer<'de>, T: Deserialize<'de>>(input: D) -> Result<Arc<T>, D::Error> {
    T::deserialize(input).map(Arc::new)
}

fn optional_arc<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    input: D,
) -> Result<Option<Arc<T>>, D::Error> {
    Option::<T>::deserialize(input).map(|value| value.map(Arc::new))
}

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn literal(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a literal parses")
}

fn data_dir() -> ResolverChain {
    let map = HashMap::from([("@data".to_string(), "/var/lib/app".to_string())]);

    ResolverChain(vec![Box::new(MapResolver(map))])
}

fn bind<T: aquifer::Config>(mut tree: ConfigValue) -> T {
    T::DEFAULTS.fill_missing(&mut tree).expect("fill defaults");

    decode(&tree, &data_dir()).expect("bind the filled tree")
}

fn nested_keys(spec: DefaultSpec) -> Vec<&'static str> {
    let DefaultSpec::Fields(fields) = spec else {
        panic!("expected struct field defaults, got {spec:?}");
    };

    fields
        .iter()
        .filter(|field| matches!(field, FieldDefault::Nested { .. }))
        .map(FieldDefault::key)
        .collect()
}

#[test]
fn absent_sections_are_created_with_their_defaults() {
    let app: AppConfig = bind(table(vec![]));

    assert_eq!(app.database.path, PathBuf::from("/var/lib/app/app.db"));
    assert_eq!(app.database.pool, 4);
    assert_eq!(
        *app.sync,
        SyncConfig {
            interval_secs: None,
            peer: None
        }
    );
}

#[test]
fn absent_optional_sections_stay_none() {
    let app: AppConfig = bind(table(vec![]));

    assert!(app.replica.is_none());
    assert!(app.cache.is_none());
}

#[test]
fn present_optional_sections_get_their_defaults() {
    let tree = table(vec![
        ("replica", table(vec![("pool", literal("2"))])),
        ("cache", table(vec![])),
    ]);

    let app: AppConfig = bind(tree);
    let replica = app.replica.expect("the replica table is present");
    let cache = app.cache.expect("the cache table is present");

    assert_eq!(replica.pool, 2);
    assert_eq!(replica.path, PathBuf::from("/var/lib/app/app.db"));
    assert_eq!(cache.pool, 4);
}

#[test]
fn file_values_win_over_nested_defaults() {
    let tree = table(vec![(
        "database",
        table(vec![("path", literal("/tmp/override.db"))]),
    )]);

    let app: AppConfig = bind(tree);

    assert_eq!(app.database.path, PathBuf::from("/tmp/override.db"));
    assert_eq!(app.database.pool, 4);
}

#[test]
fn sections_are_keyed_by_their_serde_names() {
    let renamed: Renamed = bind(table(vec![]));

    assert_eq!(nested_keys(Renamed::DEFAULTS), ["read-replica", "db"]);
    assert_eq!(renamed.read_replica.pool, 4);
    assert_eq!(renamed.primary.pool, 4);
}

#[test]
fn a_variant_field_can_be_a_nested_section() {
    let selected = table(vec![("Sqlite", table(vec![]))]);

    let storage: Storage = bind(selected);
    let fallback: Storage = bind(table(vec![]));

    assert_eq!(
        storage,
        Storage::Sqlite {
            database: DatabaseConfig {
                path: PathBuf::from("/var/lib/app/app.db"),
                pool: 4,
            }
        }
    );
    assert_eq!(fallback, Storage::Memory);
}

#[test]
fn a_nested_field_is_not_required_in_the_schema() {
    let aquifer::schema::ConfigShape::Struct(fields) = AppConfig::SCHEMA.shape else {
        panic!("expected a struct schema");
    };

    assert!(fields.iter().all(|field| !field.required));
    assert!(fields.iter().all(|field| field.default.is_none()));
}

#[cfg(feature = "toml")]
mod manager {
    use aquifer::{ConfigManager, Toml};

    use super::*;

    #[derive(Debug, Deserialize, Config)]
    struct Server {
        #[config(default = "localhost")]
        host: String,
        #[config(default = "${app.server.host}:8080")]
        addr: String,
    }

    #[derive(Debug, Deserialize, Config)]
    struct App {
        #[config(nested)]
        server: Server,
    }

    fn manager(text: &str) -> ConfigManager<Toml> {
        ConfigManager::<Toml>::from_str(text)
            .expect("parse the config")
            .with_resolvers(data_dir())
    }

    #[test]
    fn a_parent_binds_without_its_sections_tables() {
        let manager = manager("[app]\n");

        let app = manager.get_config::<AppConfig>("app").expect("bind app");

        assert_eq!(app.database.path, PathBuf::from("/var/lib/app/app.db"));
        assert!(app.replica.is_none());
    }

    #[test]
    fn a_section_default_resolves_at_its_real_path() {
        let manager = manager("[app.server]\nhost = \"example.com\"\n");

        let app = manager.get_config::<App>("app").expect("bind app");

        assert_eq!(app.server.host, "example.com");
        assert_eq!(app.server.addr, "example.com:8080");
    }

    #[test]
    fn a_registered_parent_seeds_its_sections_defaults() {
        let manager = manager("").with_config::<App>("app");

        let host: String = manager
            .get("app.server.host")
            .expect("read a seeded default");

        assert_eq!(host, "localhost");
    }
}
