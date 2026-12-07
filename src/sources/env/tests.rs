//! The environment layer: name mapping, literal values, bad input and binding.

use super::*;
use crate::ConfigStr;

/// A literal string leaf.
fn literal(text: &str) -> ConfigValue {
    ConfigValue::Str(ConfigStr::literal(text))
}

/// The layer `env` reads.
fn layer(env: &Env) -> ConfigValue {
    env.read()
        .expect("the layer builds")
        .expect("an environment layer is always present")
}

/// The [`EnvError`] reading `env` fails with.
fn env_error(env: &Env) -> EnvError {
    let error = env.read().expect_err("the layer is invalid");

    let kind = error.into_kind();
    let ConfigErrorKind::Source { origin, source } = kind else {
        panic!("an environment layer fails as a source, got {kind:?}");
    };

    assert_eq!(origin, *env.origin(), "the error names the layer");

    *source
        .downcast::<EnvError>()
        .expect("the cause is an EnvError")
}

#[test]
fn names_map_to_lowercased_paths_nested_on_double_underscores() {
    let cases = [
        ("APP_SERVER__PORT", "server.port"),
        ("APP_LOG_LEVEL", "log_level"),
        ("APP_DB__POOL__MAX_SIZE", "db.pool.max_size"),
        ("APP_Mixed__CaSe_Key", "mixed.case_key"),
        ("APP_port", "port"),
    ];

    for (name, path) in cases {
        let env = Env::from_vars("APP_", [(name, "value")]);

        let tree = layer(&env);

        assert_eq!(
            tree.get_path(path),
            Some(&literal("value")),
            "{name} maps to {path}"
        );
    }
}

#[test]
fn separator_picks_what_nests() {
    let single = Env::from_vars("APP_", [("APP_SERVER_PORT", "1")]).separator("_");
    let none = Env::from_vars("APP_", [("APP_SERVER__PORT", "1")]).separator("");
    let upper = Env::from_vars("APP_", [("APP_SERVERXPORT", "1")]).separator("X");

    assert_eq!(layer(&single).get_path("server.port"), Some(&literal("1")));
    assert_eq!(
        layer(&none),
        ConfigValue::Table(vec![("server__port".to_string(), literal("1"))]),
        "an empty separator nests nothing"
    );
    assert_eq!(
        layer(&upper).get_path("server.port"),
        Some(&literal("1")),
        "the separator matches before lowercasing"
    );
}

#[test]
fn variables_without_the_exact_prefix_are_ignored() {
    let env = Env::from_vars(
        "APP_",
        [
            ("APP_A", "1"),
            ("OTHER_B", "2"),
            ("app_c", "3"),
            ("XAPP_D", "4"),
            ("APP", "5"),
        ],
    );

    let tree = layer(&env);

    assert_eq!(
        tree,
        ConfigValue::Table(vec![("a".to_string(), literal("1"))])
    );
}

#[test]
fn no_variable_is_an_empty_table() {
    let env = Env::from_vars("APP_", [("HOME", "/root")]);

    let tree = layer(&env);

    assert_eq!(tree, ConfigValue::Table(Vec::new()));
}

#[test]
fn values_are_literal_strings() {
    let env = Env::from_vars(
        "APP_",
        [
            ("APP_COST", "${5}"),
            ("APP_HOME", "${HOME}"),
            ("APP_OPEN", "${"),
        ],
    );

    let tree = layer(&env);

    assert_eq!(tree.get_path("cost"), Some(&literal("${5}")));
    assert_eq!(tree.get_path("home"), Some(&literal("${HOME}")));
    assert_eq!(
        tree.get_path("open"),
        Some(&literal("${")),
        "an unterminated placeholder is text too"
    );
}

#[test]
fn values_bind_as_written() {
    let env = Env::from_vars("APP_", [("APP_COST", "${5}"), ("APP_HOME", "${HOME}")]);

    let manager = crate::ConfigManager::builder()
        .source(env)
        .load()
        .expect("the layer loads");

    assert_eq!(manager.get::<String>("cost").expect("cost"), "${5}");
    assert_eq!(manager.get::<String>("home").expect("home"), "${HOME}");
}

#[test]
fn a_later_name_wins_when_names_differ_only_in_case() {
    let forward = Env::from_vars("APP_", [("APP_PORT", "upper"), ("APP_port", "lower")]);
    let backward = Env::from_vars("APP_", [("APP_port", "lower"), ("APP_PORT", "upper")]);
    let nested = Env::from_vars(
        "APP_",
        [("APP_server__PORT", "lower"), ("APP_SERVER__port", "upper")],
    );

    assert_eq!(
        layer(&forward).get_path("port"),
        Some(&literal("lower")),
        "APP_port sorts after APP_PORT"
    );
    assert_eq!(
        layer(&backward).get_path("port"),
        Some(&literal("lower")),
        "the order the variables are listed in does not matter"
    );
    assert_eq!(
        layer(&nested).get_path("server.port"),
        Some(&literal("lower")),
        "APP_server__PORT sorts after APP_SERVER__port"
    );
}

#[test]
fn a_later_entry_with_the_same_name_wins() {
    let env = Env::from_vars("APP_", [("APP_A", "first"), ("APP_A", "second")]);

    let tree = layer(&env);

    assert_eq!(tree.get_path("a"), Some(&literal("second")));
}

#[test]
fn an_empty_path_segment_fails_naming_the_variable() {
    let names = ["APP___X", "APP_X__", "APP_", "APP_A____B"];

    for name in names {
        let env = Env::from_vars("APP_", [(name, "hunter2")]);

        let error = env_error(&env);

        assert_eq!(
            error,
            EnvError::EmptySegment {
                name: name.to_string()
            },
            "{name} has an empty segment"
        );
    }
}

#[test]
fn a_value_where_another_variable_nests_fails_naming_both() {
    let cases = [
        (
            [("APP_SERVER", "x"), ("APP_SERVER__PORT", "1")],
            ("APP_SERVER", "APP_SERVER__PORT"),
        ),
        (
            [("APP_SERVER__PORT", "1"), ("APP_SERVER", "x")],
            ("APP_SERVER", "APP_SERVER__PORT"),
        ),
        (
            [("APP_server", "x"), ("APP_SERVER__PORT", "1")],
            ("APP_server", "APP_SERVER__PORT"),
        ),
        (
            [("APP_A__B", "x"), ("APP_A__B__C", "1")],
            ("APP_A__B", "APP_A__B__C"),
        ),
    ];

    for (vars, (scalar, nested)) in cases {
        let env = Env::from_vars("APP_", vars);

        let error = env_error(&env);

        assert_eq!(
            error,
            EnvError::Conflict {
                scalar: scalar.to_string(),
                nested: nested.to_string()
            },
            "{vars:?} conflict"
        );
    }
}

#[test]
fn errors_name_variables_never_values() {
    let conflict = Env::from_vars(
        "APP_",
        [("APP_DB", "hunter2"), ("APP_DB__PASSWORD", "swordfish")],
    );
    let empty = Env::from_vars("APP_", [("APP___TOKEN", "hunter2")]);

    let conflict = conflict.read().expect_err("a conflict").to_string();
    let empty = empty.read().expect_err("an empty segment").to_string();

    assert_eq!(
        conflict,
        "failed to read config source 'env:APP_*': environment variable 'APP_DB' sets a value \
         where 'APP_DB__PASSWORD' nests a key"
    );
    assert_eq!(
        empty,
        "failed to read config source 'env:APP_*': environment variable 'APP___TOKEN' has an \
         empty path segment"
    );

    for message in [conflict, empty] {
        assert!(!message.contains("hunter2"), "{message}");
        assert!(!message.contains("swordfish"), "{message}");
    }
}

#[cfg(unix)]
#[test]
fn variables_that_are_not_utf8_are_skipped() {
    use std::os::unix::ffi::OsStringExt;

    let bad_name = OsString::from_vec(b"APP_BAD\xff".to_vec());
    let bad_value = OsString::from_vec(b"\xff".to_vec());
    let env = Env::from_vars(
        "APP_",
        [
            (bad_name, OsString::from("1")),
            (OsString::from("APP_VALUE"), bad_value),
            (OsString::from("APP_GOOD"), OsString::from("2")),
        ],
    );

    let tree = layer(&env);

    assert_eq!(
        tree,
        ConfigValue::Table(vec![("good".to_string(), literal("2"))])
    );
}

#[test]
fn origin_names_the_prefix_and_nothing_is_watched() {
    let env = Env::from_vars("APP_", [("APP_TOKEN", "hunter2")]);
    let everything = Env::prefixed("");

    assert_eq!(
        env.origin(),
        &Origin::Env {
            prefix: "APP_".into()
        }
    );
    assert_eq!(env.origin().to_string(), "env:APP_*");
    assert_eq!(everything.origin().to_string(), "env:*");
    assert_eq!(env.origin().path(), None);
    assert_eq!(env.watch(), None);
    assert!(
        !format!("{env:?}").contains("hunter2"),
        "Debug shows no value"
    );
}

#[test]
fn prefixed_reads_the_process_environment() {
    let expected = env!("CARGO_PKG_NAME");
    let env = Env::prefixed("CARGO_PKG_");

    assert_eq!(
        std::env::var("CARGO_PKG_NAME").as_deref(),
        Ok(expected),
        "the test runner sets the package's variables"
    );

    let tree = layer(&env);

    assert_eq!(tree.get_path("name"), Some(&literal(expected)));
}

#[cfg(all(feature = "toml", feature = "serde"))]
#[test]
fn an_env_layer_over_a_file_binds_coerced_values() {
    use tempfile::TempDir;

    use crate::sources::tests::write;

    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct Server {
        host: String,
        port: u16,
        debug: bool,
    }

    crate::codec_via_serde!(Server);

    let dir = TempDir::new().expect("create a temp dir");
    let file = write(
        dir.path(),
        "app.toml",
        "[server]\nhost = \"localhost\"\nport = 80\ndebug = false\n",
    );
    let env = Env::from_vars(
        "APP_",
        [("APP_SERVER__PORT", "8080"), ("APP_SERVER__DEBUG", "true")],
    );

    let manager = crate::ConfigManager::builder()
        .file(&file)
        .source(env)
        .load()
        .expect("the layers load");

    assert_eq!(
        manager.get::<Server>("server").expect("bind the server"),
        Server {
            host: "localhost".to_string(),
            port: 8080,
            debug: true,
        }
    );
    assert_eq!(
        manager.sources(),
        [
            Origin::File(file),
            Origin::Env {
                prefix: "APP_".into()
            }
        ]
    );
}
