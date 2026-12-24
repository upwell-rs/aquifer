//! `aquifer::defaults!` end to end: a file compiled into a `static` loads through
//! `.defaults(&D)` exactly as the same text read at runtime by a `Memory` source.

#![cfg(all(feature = "embed", feature = "toml"))]

use aquifer::sources::{Memory, Origin};
use aquifer::{ConfigManager, Defaults, Toml};

static TOML: Defaults = aquifer::defaults!("tests/fixtures/defaults.toml");

/// A manager whose only layer is `defaults`.
fn compiled(defaults: &Defaults) -> ConfigManager {
    ConfigManager::builder()
        .defaults(defaults)
        .load()
        .expect("the compiled defaults load")
}

#[test]
fn compiled_defaults_load_as_the_base() {
    let manager = compiled(&TOML);

    assert_eq!(manager.sources(), [Origin::Memory("defaults.toml".into())]);
    assert_eq!(manager.get::<String>("name").expect("name is set"), "demo");
    assert_eq!(
        manager.get::<u16>("port").expect("port has a default"),
        8080
    );
    assert_eq!(
        manager.get::<String>("price").expect("price is set"),
        "${LITERAL}"
    );
    assert_eq!(
        manager
            .get::<Vec<u16>>("server.ports")
            .expect("ports are set"),
        [80, 443]
    );
    assert_eq!(
        manager.get::<f64>("edges.inf").expect("inf is set"),
        f64::INFINITY
    );
    assert!(
        manager
            .get::<f64>("edges.nan")
            .expect("nan is set")
            .is_nan()
    );
    assert!(
        manager
            .get::<f64>("server.negative_zero")
            .expect("-0.0 is set")
            .is_sign_negative()
    );
}

#[test]
fn sources_override_compiled_defaults() {
    let manager = ConfigManager::builder()
        .source(Memory::new(Toml, "name = \"override\"\n"))
        .defaults(&TOML)
        .load()
        .expect("the load succeeds");

    assert_eq!(
        manager.get::<String>("name").expect("name is set"),
        "override"
    );
    assert_eq!(
        manager
            .get::<String>("server.host")
            .expect("the base still fills"),
        "localhost"
    );
}

#[test]
fn the_macro_is_an_expression_outside_a_static_too() {
    let defaults = aquifer::defaults!("tests/fixtures/defaults.toml", format = Toml);

    assert_eq!(defaults.label(), "defaults.toml");
    assert_eq!(
        compiled(&defaults)
            .get::<String>("name")
            .expect("name is set"),
        "demo"
    );
}

/// The raw tree a `ConfigValue` read returns, which `serde-blanket` compiles out.
#[cfg(not(feature = "serde-blanket"))]
mod tree {
    use aquifer::ConfigValue;

    use super::*;

    /// The manager's whole raw tree, each NaN replaced by a marker so trees compare equal.
    fn raw_tree(manager: &ConfigManager) -> ConfigValue {
        without_nan(manager.get::<ConfigValue>("").expect("the root reads"))
    }

    fn without_nan(value: ConfigValue) -> ConfigValue {
        match value {
            ConfigValue::Float(float) if float.is_nan() => {
                ConfigValue::parsed_str("NaN marker").expect("a literal")
            }
            ConfigValue::Array(items) => {
                ConfigValue::Array(items.into_iter().map(without_nan).collect())
            }
            ConfigValue::Table(entries) => ConfigValue::Table(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, without_nan(value)))
                    .collect(),
            ),
            other => other,
        }
    }

    /// Asserts `defaults` loads into the same raw tree as `text` read by a `Memory` source of
    /// format `F`.
    fn assert_same_as_runtime<F: aquifer::Format + aquifer::ConfigFormats>(
        defaults: &Defaults,
        format: F,
        text: &str,
    ) {
        let runtime = ConfigManager::builder()
            .source(Memory::new(format, text))
            .load()
            .expect("the runtime parse loads");

        assert_eq!(raw_tree(&compiled(defaults)), raw_tree(&runtime));
    }

    #[test]
    fn toml_matches_runtime_parse() {
        assert_same_as_runtime(&TOML, Toml, include_str!("fixtures/defaults.toml"));
    }

    #[cfg(feature = "yaml")]
    #[test]
    fn yaml_matches_runtime_parse() {
        static YAML: Defaults = aquifer::defaults!("tests/fixtures/defaults.yaml");

        assert_same_as_runtime(&YAML, aquifer::Yaml, include_str!("fixtures/defaults.yaml"));
    }

    #[cfg(feature = "json")]
    #[test]
    fn json_matches_runtime_parse() {
        static JSON: Defaults = aquifer::defaults!("tests/fixtures/defaults.json", format = Json);

        assert_same_as_runtime(&JSON, aquifer::Json, include_str!("fixtures/defaults.json"));
    }

    #[cfg(feature = "sonic-rs")]
    #[test]
    fn sonic_json_matches_runtime_parse() {
        static SONIC: Defaults =
            aquifer::defaults!("tests/fixtures/defaults.json", format = SonicJson);

        assert_same_as_runtime(
            &SONIC,
            aquifer::SonicJson,
            include_str!("fixtures/defaults.json"),
        );
    }
}
