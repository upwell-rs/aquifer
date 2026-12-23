//! A table holds a key once, in every format: a repeated key is an error at any depth that names
//! neither the key nor a value, and so is a null key.

#[cfg(any(feature = "toml", feature = "yaml"))]
use super::reads;
use super::syntax::{PLANTED, assert_rejects_without_quoting};
use super::syntax_error;
#[cfg(any(feature = "toml", feature = "yaml"))]
use crate::ConfigValue;
use crate::format::{ConfigFormats, Format, Location, parse};

/// The reason given for a repeated key by every format but TOML, whose parser finds it itself.
#[cfg(any(
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
const REPEATED: &str = "a table key is repeated";

/// Asserts `F` rejects `document`, whose repeated key and values hold [`PLANTED`], quoting
/// nothing of it, for `reason` and at the one-based line and column `at`, when `F` locates it.
fn assert_repeats<F: Format + ConfigFormats>(
    document: &str,
    reason: &str,
    at: Option<(usize, usize)>,
) {
    let document = document.replace('@', PLANTED);
    assert_rejects_without_quoting::<F>(&document);

    let error = parse::<F>(&document).expect_err("a key is repeated");
    let syntax = syntax_error(&error);

    assert_eq!(syntax.reason(), Some(reason), "{document}");
    assert_eq!(
        syntax.location(),
        at.map(|(line, column)| Location { line, column }),
        "{document}"
    );
}

#[cfg(any(feature = "toml", feature = "yaml"))]
fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

#[cfg(feature = "toml")]
mod toml {
    //! Repeated keys in TOML.

    use super::*;
    use crate::format::Toml;

    #[test]
    fn a_repeated_toml_key_is_an_error() {
        assert_repeats::<Toml>("@ = \"@\"\n@ = \"@\"\n", "duplicate key", Some((2, 1)));
        assert_repeats::<Toml>(
            "[a.b]\n@ = \"@\"\n@ = \"@\"\n",
            "duplicate key",
            Some((3, 1)),
        );
    }

    #[test]
    fn dotted_and_extended_toml_tables_repeat_no_key() {
        let one = ConfigValue::Int(1);

        assert_eq!(
            reads::<Toml>("a.b = 1\na.c = 1\n"),
            table(vec![(
                "a",
                table(vec![("b", one.clone()), ("c", one.clone())])
            )])
        );
        assert_eq!(
            reads::<Toml>("[a.b]\nx = 1\n[a]\nc = 1\n[a.d]\nx = 1\n"),
            table(vec![(
                "a",
                table(vec![
                    ("b", table(vec![("x", one.clone())])),
                    ("c", one.clone()),
                    ("d", table(vec![("x", one)])),
                ])
            )])
        );
    }
}

#[cfg(feature = "yaml")]
mod yaml {
    //! Repeated and null keys in YAML.

    use super::*;
    use crate::format::Yaml;

    #[test]
    fn a_repeated_yaml_key_is_an_error() {
        assert_repeats::<Yaml>("@: '@'\n@: '@'\n", REPEATED, Some((1, 1)));
        assert_repeats::<Yaml>("a:\n  b:\n    @: '@'\n    @: '@'\n", REPEATED, Some((3, 5)));
        assert_repeats::<Yaml>("a:\n  - {@: 1, @: 2}\n", REPEATED, Some((2, 5)));
    }

    #[test]
    fn yaml_keys_of_the_same_text_are_repeated() {
        for document in ["1: @\n'1': b\n", "true: @\n'true': b\n", "1.0: @\n1: b\n"] {
            assert_repeats::<Yaml>(document, REPEATED, Some((1, 1)));
        }
    }

    #[test]
    fn a_null_yaml_key_is_an_error() {
        assert_repeats::<Yaml>("~: '@'\n", "a table key is null", Some((1, 1)));
    }

    /// A merge key is not applied: it reads as an entry named `<<`, beside the key it would
    /// have set.
    #[test]
    fn a_yaml_merge_key_beside_an_override_repeats_no_key() {
        let base = table(vec![("x", ConfigValue::Int(1))]);

        let parsed = reads::<Yaml>("base: &base {x: 1}\nmain:\n  <<: *base\n  x: 2\n");

        assert_eq!(
            parsed,
            table(vec![
                ("base", base.clone()),
                (
                    "main",
                    table(vec![("<<", base), ("x", ConfigValue::Int(2))])
                ),
            ])
        );
    }
}

/// Repeated keys in JSON, at the root, in a nested table and in a table inside an array.
#[cfg(any(feature = "json", feature = "json5", feature = "sonic-rs"))]
const JSON: [&str; 3] = [
    r#"{"@": "@", "@": "@"}"#,
    r#"{"a": {"b": {"@": "@", "@": "@"}}}"#,
    r#"{"a": [{"@": "@", "@": "@"}]}"#,
];

#[cfg(feature = "json")]
#[test]
fn a_repeated_json_key_is_an_error() {
    for document in JSON {
        assert_repeats::<crate::format::Json>(document, REPEATED, None);
    }
}

#[cfg(feature = "sonic-rs")]
#[test]
fn a_repeated_sonic_json_key_is_an_error() {
    for document in JSON {
        assert_repeats::<crate::format::SonicJson>(document, REPEATED, None);
    }
}

#[cfg(feature = "json5")]
#[test]
fn a_repeated_json5_key_is_an_error() {
    for document in JSON.into_iter().chain(["{a: '@', 'a': '@'}"]) {
        assert_repeats::<crate::format::Json5>(document, REPEATED, None);
    }
}

#[cfg(feature = "ron")]
mod ron {
    //! Repeated and null keys in RON.

    use super::*;
    use crate::format::Ron;

    #[test]
    fn a_repeated_ron_key_is_an_error() {
        assert_repeats::<Ron>("(a: \"@\", a: \"@\")", REPEATED, Some((1, 24)));
        assert_repeats::<Ron>(
            "(a: {\n  \"@\": 1,\n  \"@\": 2,\n})",
            REPEATED,
            Some((3, 4)),
        );
        assert_repeats::<Ron>("{1: \"@\", \"1\": 2}", REPEATED, Some((1, 25)));
    }

    #[test]
    fn a_null_ron_key_is_an_error() {
        for (document, at) in [
            ("{(): \"@\"}", (1, 2)),
            ("{None: \"@\"}", (1, 2)),
            ("{Foo: \"@\"}", (1, 5)),
        ] {
            assert_repeats::<Ron>(document, "a table key is null", Some(at));
        }
    }
}
