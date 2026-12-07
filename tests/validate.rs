//! `#[config(validate)]`: vetter's `#[validate(..)]` rules, expanded by `#[derive(Config)]`, run
//! on every typed read and reload staging, and report each violation at its full config path.
//!
//! The values come from `Env::from_vars` and a `ConfigOverlay`, so the tests need no format
//! feature and run with `validate` alone.

#![cfg(feature = "validate")]

use aquifer::sources::Env;
use aquifer::{
    Config, ConfigError, ConfigErrorKind, ConfigManager, ConfigOverlay, Invalid, ReloadError,
    Reloader, Violation,
};
use serde::Deserialize;
use vetter::{ErrorKind, ValidationError};

/// A server whose fields and nested pool carry vetter's rules.
#[derive(Debug, Deserialize, Config)]
#[config(validate)]
struct Server {
    #[validate(length(min = 1, max = 253))]
    host: String,
    #[validate(range(min = 1, max = 65535))]
    port: u16,
    #[validate(nested)]
    pool: Pool,
}

/// A pool with an upper bound.
#[derive(Debug, Deserialize, Config)]
#[config(validate)]
struct Pool {
    #[validate(range(max = 64))]
    max: u32,
}

/// An edge whose pool is optional.
#[derive(Debug, Deserialize, Config)]
#[config(validate)]
struct Edge {
    #[validate(nested)]
    pool: Option<Pool>,
}

/// A window whose bounds a `schema` function keeps ordered.
#[derive(Debug, Deserialize, Config)]
#[config(validate)]
#[validate(schema = check_order)]
struct Window {
    low: u32,
    high: u32,
}

/// `Server`'s fields and rules without `#[config(validate)]`, so nothing is checked.
#[derive(Debug, Deserialize, Config)]
struct Unchecked {
    #[validate(length(min = 1, max = 253))]
    host: String,
    #[validate(range(min = 1, max = 65535))]
    port: u16,
}

fn check_order(window: &Window) -> Result<(), ValidationError> {
    if window.low > window.high {
        return Err(ValidationError::invalid(ErrorKind::Other, "order"));
    }

    Ok(())
}

/// A manager over `APP_`-prefixed variables, nested on `.`.
fn manager(vars: &[(&str, &str)]) -> ConfigManager {
    let env = Env::from_vars("APP_", vars.iter().copied()).separator(".");

    ConfigManager::builder()
        .source(env)
        .load()
        .expect("the variables load")
}

/// The violations of an `Invalid` error, failing on any other error.
fn invalid(error: &ConfigError) -> &Invalid {
    match error.kind() {
        ConfigErrorKind::Invalid { invalid, .. } => invalid,
        _ => panic!("expected an Invalid error, got {error:?}"),
    }
}

fn paths(invalid: &Invalid) -> Vec<&str> {
    invalid.iter().map(Violation::path).collect()
}

#[test]
fn valid_reads() {
    let manager = manager(&[
        ("APP_SERVER.HOST", "localhost"),
        ("APP_SERVER.PORT", "8080"),
        ("APP_SERVER.POOL.MAX", "16"),
    ]);

    let server = manager
        .get_config::<Server>("server")
        .expect("a valid server");

    assert_eq!(server.host, "localhost");
    assert_eq!((server.port, server.pool.max), (8080, 16));
}

#[test]
fn all_violations_with_paths() {
    let manager = manager(&[
        ("APP_SERVER.HOST", ""),
        ("APP_SERVER.PORT", "0"),
        ("APP_SERVER.POOL.MAX", "99"),
    ]);

    let error = manager
        .get_config::<Server>("server")
        .expect_err("three fields are out of bounds");
    let invalid = invalid(&error);
    let rules: Vec<&str> = invalid.iter().map(Violation::rule).collect();
    let messages: Vec<&str> = invalid.iter().map(Violation::message).collect();

    assert_eq!(
        paths(invalid),
        ["server.host", "server.port", "server.pool.max"]
    );
    assert_eq!(rules, ["length", "range", "range"]);
    assert_eq!(
        messages,
        [
            "length out of bounds (between 1 and 253)",
            "value out of range (between 1 and 65535)",
            "value out of range (at most 64)",
        ]
    );
    assert!(!error.to_string().contains("99"), "{error}");
}

#[test]
fn optional_nested() {
    let invalid_pool = manager(&[("APP_SERVER.POOL.MAX", "99")]);
    let no_pool = manager(&[("APP_OTHER", "1")]);

    let error = invalid_pool
        .get_config::<Edge>("server")
        .expect_err("the pool is out of bounds");
    let edge = no_pool
        .get_config::<Edge>("server")
        .expect("an absent pool is not checked");

    assert_eq!(paths(invalid(&error)), ["server.pool.max"]);
    assert!(edge.pool.is_none());
}

#[test]
fn schema_check() {
    let manager = manager(&[("APP_SERVER.LOW", "9"), ("APP_SERVER.HIGH", "3")]);

    let error = manager
        .get_config::<Window>("server")
        .expect_err("the bounds are unordered");
    let invalid = invalid(&error);

    assert_eq!(paths(invalid), ["server"]);
    assert_eq!(invalid.iter().next().map(Violation::rule), Some("order"));
}

#[test]
fn root_binding_reports_paths_unprefixed() {
    let manager = manager(&[("APP_LOW", "9"), ("APP_HIGH", "3"), ("APP_MAX", "99")]);

    let window = manager
        .get_config::<Window>("")
        .expect_err("the bounds are unordered");
    let pool = manager
        .get_config::<Pool>("")
        .expect_err("the pool is out of bounds");

    assert_eq!(paths(invalid(&window)), [""]);
    assert_eq!(paths(invalid(&pool)), ["max"]);
}

#[test]
fn unflagged_type_not_checked() {
    let manager = manager(&[("APP_SERVER.HOST", ""), ("APP_SERVER.PORT", "0")]);

    let server = manager
        .get_config::<Unchecked>("server")
        .expect("rules without `#[config(validate)]` are inert");

    assert_eq!((server.host.as_str(), server.port), ("", 0));
}

#[test]
fn reload_rejected_keeps_previous() {
    let reloader = Reloader::new(manager(&[("APP_POOL.MAX", "4")]));
    let live = reloader.bind::<Pool>("pool").expect("a valid pool");
    let mut overlay = ConfigOverlay::default();

    overlay.set("pool.max", "99").expect("a valid overlay path");

    let Err(error) = reloader.stage_with(&overlay) else {
        panic!("a pool above its bound fails validation");
    };

    let ReloadError::Bind { source, .. } = &error else {
        panic!("expected a Bind error, got {error:?}");
    };

    assert_eq!(paths(invalid(source)), ["pool.max"]);
    assert_eq!(live.get().max, 4);
    assert_eq!(reloader.generation(), 0);
    assert_eq!(
        reloader
            .get::<Pool>("pool")
            .expect("the committed pool")
            .max,
        4
    );
}
