use std::collections::HashMap;
use std::fs;

use super::super::ConfigManager;
use crate::managed::ConfigErrorKind;
use crate::{Files, Toml};
use crate::{MapResolver, ResolverChain};
use tempfile::{Builder, TempDir};

fn temp_config_dir() -> TempDir {
    Builder::new()
        .prefix("aquifer-source-")
        .tempdir()
        .expect("create isolated config directory")
}

fn ambient_sentinels() -> ResolverChain {
    let values = HashMap::from([("AXUM_PORT".to_string(), "49152".to_string())]);

    ResolverChain(vec![Box::new(MapResolver(values))])
}

#[test]
fn exact_file_requires_a_supported_extension() {
    let directory = temp_config_dir();
    let path = directory.path().join("application.json");

    fs::write(&path, "{}").expect("write unsupported config");

    let error = match ConfigManager::builder()
        .formats::<Toml>()
        .plan(Files::exact(&path))
        .load()
    {
        Ok(_) => panic!("unsupported config extension was accepted"),
        Err(error) => error,
    };

    assert!(
        matches!(error.kind(), ConfigErrorKind::UnsupportedFormat { path: error_path } if *error_path == path)
    );
}

#[test]
fn empty_explicit_chain_ignores_an_in_memory_axum_sentinel() {
    const CONFIG: &str = "[axum]\nport = \"${AXUM_PORT:3000}\"\n";

    let ambient = ConfigManager::<Toml>::from_str(CONFIG)
        .expect("parse ambient control")
        .with_resolvers(ambient_sentinels());
    let isolated = ConfigManager::<Toml>::from_str(CONFIG)
        .expect("parse isolated config")
        .with_resolvers(ambient_sentinels())
        .with_resolvers(ResolverChain::empty());

    assert_eq!(
        ambient.get::<u16>("axum.port").expect("ambient port"),
        49152
    );
    assert_eq!(
        isolated.get::<u16>("axum.port").expect("default port"),
        3000
    );
}
