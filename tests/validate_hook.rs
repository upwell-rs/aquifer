//! `Config::validate` written by hand, without vetter: every typed read and every reload
//! staging runs it, and a failure names each violation at its full config path.
//!
//! The values come from `Env::from_vars` and a `ConfigOverlay`, so the tests need no format
//! feature and run in every feature set.

use aquifer::sources::Env;
use aquifer::{
    Codec, Config, ConfigErrorKind, ConfigManager, ConfigOverlay, ConfigReader, Invalid,
    ReloadError, Reloader, Resolve, TemplateError, Violation,
};

/// A connection pool whose bounds its hook checks by hand.
#[derive(Debug)]
struct Pool {
    min: u32,
    max: u32,
}

impl Codec for Pool {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            min: reader.get("min")?,
            max: reader.get("max")?,
        })
    }
}

impl Config for Pool {
    const NAME: &'static str = "Pool";

    fn validate(&self) -> Result<(), Invalid> {
        let mut invalid = Invalid::new();

        if self.min > self.max {
            invalid.push("min", "order", "min must not exceed max");
        }

        if self.max > 64 {
            invalid.push("max", "range", "at most 64");
        }

        invalid.into_result()
    }
}

/// A type whose hook fails above a limit without recording a violation.
#[derive(Debug)]
struct Silent {
    min: u32,
}

impl Codec for Silent {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            min: reader.get("min")?,
        })
    }
}

impl Config for Silent {
    const NAME: &'static str = "Silent";

    fn validate(&self) -> Result<(), Invalid> {
        if self.min > 5 {
            return Err(Invalid::new());
        }

        Ok(())
    }
}

/// A type that keeps the default hook.
#[derive(Debug)]
struct Plain {
    max: u32,
}

impl Codec for Plain {
    fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        Ok(Self {
            max: reader.get("max")?,
        })
    }
}

impl Config for Plain {
    const NAME: &'static str = "Plain";
}

/// A manager over `APP_`-prefixed variables, nested on `.`.
fn manager(vars: &[(&str, &str)]) -> ConfigManager {
    let env = Env::from_vars("APP_", vars.iter().copied()).separator(".");

    ConfigManager::builder()
        .source(env)
        .load()
        .expect("the variables load")
}

/// An overlay setting `path` to `literal`.
fn overlay(path: &str, literal: &str) -> ConfigOverlay {
    let mut overlay = ConfigOverlay::default();

    overlay.set(path, literal).expect("a valid overlay path");

    overlay
}

#[test]
fn valid_config_reads() {
    let manager = manager(&[("APP_POOL.MIN", "1"), ("APP_POOL.MAX", "4")]);

    let pool = manager.get_config::<Pool>("pool").expect("a valid pool");

    assert_eq!((pool.min, pool.max), (1, 4));
}

#[test]
fn every_violation_reported_with_binding_path() {
    let manager = manager(&[("APP_POOL.MIN", "99"), ("APP_POOL.MAX", "70")]);

    let error = manager
        .get_config::<Pool>("pool")
        .expect_err("both bounds are wrong");
    let message = error.to_string();

    let ConfigErrorKind::Invalid {
        path,
        type_name,
        invalid,
    } = error.kind()
    else {
        panic!("expected an Invalid error, got {error:?}");
    };
    let paths: Vec<&str> = invalid.iter().map(Violation::path).collect();
    let rules: Vec<&str> = invalid.iter().map(Violation::rule).collect();

    assert_eq!(path, "pool");
    assert_eq!(*type_name, Pool::NAME);
    assert_eq!(paths, ["pool.min", "pool.max"]);
    assert_eq!(rules, ["order", "range"]);

    assert!(message.contains("pool.min"), "{message}");
    assert!(message.contains("pool.max"), "{message}");
    assert!(
        !message.contains('9'),
        "the message quotes a value: {message}"
    );
}

#[test]
fn empty_invalid_is_a_failure() {
    let manager = manager(&[("APP_LIMIT.MIN", "9")]);

    let error = manager
        .get_config::<Silent>("limit")
        .expect_err("the hook failed");

    assert!(
        matches!(error.kind(), ConfigErrorKind::Invalid { invalid, .. } if invalid.is_empty()),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "invalid config at 'limit' (Silent): validation failed without recording a violation"
    );
}

#[test]
fn empty_invalid_rejects_a_reload() {
    let reloader = Reloader::new(manager(&[("APP_LIMIT.MIN", "1")]));
    let live = reloader.bind::<Silent>("limit").expect("a valid limit");

    let Err(error) = reloader.stage_with(&overlay("limit.min", "9")) else {
        panic!("the staged value fails its hook");
    };

    assert!(matches!(error, ReloadError::Bind { .. }), "{error:?}");
    assert_eq!(live.get().min, 1);
}

#[test]
fn failed_reload_keeps_previous() {
    let reloader = Reloader::new(manager(&[("APP_POOL.MIN", "1"), ("APP_POOL.MAX", "4")]));
    let live = reloader.bind::<Pool>("pool").expect("a valid pool");

    let Err(error) = reloader.stage_with(&overlay("pool.min", "9")) else {
        panic!("min above max fails validation");
    };

    let ReloadError::Bind { source, .. } = &error else {
        panic!("expected a Bind error, got {error:?}");
    };

    assert!(
        matches!(source.kind(), ConfigErrorKind::Invalid { .. }),
        "{source:?}"
    );
    assert_eq!((live.get().min, live.get().max), (1, 4));
    assert_eq!(reloader.generation(), 0);

    let committed = reloader.get::<Pool>("pool").expect("the committed pool");

    assert_eq!((committed.min, committed.max), (1, 4));
}

#[test]
fn default_hook_never_fails() {
    let manager = manager(&[("APP_PLAIN.MAX", "99")]);

    let plain = manager.get_config::<Plain>("plain").expect("no checks run");

    assert_eq!(plain.max, 99);
}
