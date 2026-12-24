//! Trees for the built-in formats' round trips and refusals, and the assertions they share.

#![allow(dead_code)]

use crate::ConfigValue;
use crate::format::{ConfigFormats, Render, RenderErrorKind, parse};

/// A named tree a format should write and read back.
pub(super) type Case = (&'static str, ConfigValue);

/// A tree a format must refuse, where and why, and text from it that the error must not show.
pub(super) struct Refused {
    pub(super) name: &'static str,
    pub(super) tree: ConfigValue,
    pub(super) path: &'static str,
    pub(super) kind: RenderErrorKind,
    pub(super) value_text: String,
}

pub(super) fn str(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

pub(super) fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// Trees every built-in format writes: a table at the root, no null, no float without a
/// fraction, and integers within `i64`.
pub(super) fn common() -> Vec<Case> {
    vec![
        (
            "scalars",
            table(vec![
                ("on", ConfigValue::Bool(true)),
                ("off", ConfigValue::Bool(false)),
                ("zero", ConfigValue::Int(0)),
                ("negative", ConfigValue::Int(-42)),
                ("i64 max", ConfigValue::Int(i64::MAX.into())),
                ("i64 min", ConfigValue::Int(i64::MIN.into())),
                ("half", ConfigValue::Float(0.5)),
                ("negative float", ConfigValue::Float(-2.25)),
                ("tiny", ConfigValue::Float(1e-300)),
                ("plain", str("plain text")),
            ]),
        ),
        (
            "nested tables",
            table(vec![(
                "server",
                table(vec![
                    (
                        "http",
                        table(vec![
                            ("port", ConfigValue::Int(8080)),
                            ("host", str("localhost")),
                        ]),
                    ),
                    ("empty", table(vec![])),
                ]),
            )]),
        ),
        (
            "arrays",
            table(vec![
                (
                    "ports",
                    ConfigValue::Array(vec![ConfigValue::Int(1), ConfigValue::Int(2)]),
                ),
                ("names", ConfigValue::Array(vec![str("a"), str("b")])),
                (
                    "matrix",
                    ConfigValue::Array(vec![
                        ConfigValue::Array(vec![ConfigValue::Int(1)]),
                        ConfigValue::Array(vec![]),
                    ]),
                ),
                (
                    "servers",
                    ConfigValue::Array(vec![
                        table(vec![("host", str("a"))]),
                        table(vec![("host", str("b"))]),
                    ]),
                ),
                (
                    "mixed",
                    ConfigValue::Array(vec![
                        ConfigValue::Int(1),
                        str("two"),
                        table(vec![("three", ConfigValue::Int(3))]),
                        ConfigValue::Array(vec![ConfigValue::Bool(true)]),
                    ]),
                ),
                ("empty", ConfigValue::Array(vec![])),
            ]),
        ),
        (
            "placeholders",
            table(vec![
                ("full", str("${HOST}")),
                ("templated", str("http://${host}:${port}/x")),
                ("adjacent", str("${A}${B}")),
                ("dotted", str("${app.server.host}")),
                ("namespace", str("${@config}")),
            ]),
        ),
        (
            "placeholder defaults",
            table(vec![
                ("default", str("${HOST:localhost}")),
                ("number default", str("${PORT:8080}")),
                ("empty default", str("${EMPTY:}")),
                ("default with a dollar", str("${URL:http://x?a=$b}")),
                ("templated", str("db=${DB:main};user=${USER:admin}")),
            ]),
        ),
        (
            "escaping",
            table(vec![
                ("quotes", str("\"double\" and 'single'")),
                ("backslash", str("C:\\path\\to")),
                ("whitespace", str("line\nbreak\ttab\r\n")),
                ("unicode", str("ünïcødé 🦀 ✓ 日本")),
                ("control", str("bell\u{7}")),
                ("escaped placeholder", str("$${LITERAL}")),
                ("dollars", str("price: $5 $")),
                ("dollar before a placeholder", str("$$${X}")),
                (
                    "other types",
                    ConfigValue::Array(vec![
                        str("true"),
                        str("null"),
                        str("1"),
                        str("1.5"),
                        str("~"),
                        str(""),
                        str(" padded "),
                    ]),
                ),
                (
                    "markup",
                    ConfigValue::Array(vec![
                        str("a: b"),
                        str("- x"),
                        str("#c"),
                        str("[x]"),
                        str("*alias"),
                        str("&anchor"),
                        str("!tag"),
                        str("// comment"),
                    ]),
                ),
            ]),
        ),
        (
            "keys",
            table(vec![
                ("weird key", ConfigValue::Int(1)),
                ("", ConfigValue::Int(2)),
                ("true", ConfigValue::Int(3)),
                ("1", ConfigValue::Int(4)),
                ("dotted.key", ConfigValue::Int(5)),
                ("ünï", ConfigValue::Int(6)),
                ("quote\"key", ConfigValue::Int(7)),
            ]),
        ),
    ]
}

/// Floats with no fraction, which the `json5` writer turns into integers.
pub(super) fn integral_floats() -> Vec<Case> {
    vec![(
        "integral floats",
        table(vec![
            ("whole", ConfigValue::Float(8080.0)),
            ("huge", ConfigValue::Float(1.5e300)),
            ("negative zero", ConfigValue::Float(-0.0)),
        ]),
    )]
}

/// Integers past `i64`, which TOML cannot hold.
pub(super) fn u64_ints() -> Vec<Case> {
    vec![(
        "u64",
        table(vec![("u64 max", ConfigValue::Int(u64::MAX.into()))]),
    )]
}

/// Nulls, which TOML cannot hold.
pub(super) fn nulls() -> Vec<Case> {
    vec![(
        "nulls",
        table(vec![
            ("nothing", ConfigValue::Null),
            (
                "list",
                ConfigValue::Array(vec![ConfigValue::Null, ConfigValue::Int(1)]),
            ),
        ]),
    )]
}

/// Documents whose root is not a table, which TOML cannot hold.
pub(super) fn roots() -> Vec<Case> {
    vec![
        ("scalar root", ConfigValue::Int(7)),
        ("string root", str("${X:y}")),
        ("null root", ConfigValue::Null),
        (
            "array root",
            ConfigValue::Array(vec![str("a"), ConfigValue::Int(1)]),
        ),
    ]
}

/// Infinite floats, which JSON cannot hold.
pub(super) fn infinities() -> Vec<Case> {
    vec![(
        "infinities",
        table(vec![
            ("up", ConfigValue::Float(f64::INFINITY)),
            ("down", ConfigValue::Float(f64::NEG_INFINITY)),
        ]),
    )]
}

/// `tree` with every table's entries sorted by key, as TOML reads them.
pub(super) fn sorted(tree: ConfigValue) -> ConfigValue {
    match tree {
        ConfigValue::Table(entries) => {
            let mut entries: Vec<(String, ConfigValue)> = entries
                .into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect();

            entries.sort_by(|(a, _), (b, _)| a.cmp(b));

            ConfigValue::Table(entries)
        }

        ConfigValue::Array(items) => ConfigValue::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// Asserts each case renders with `F` and parses back to `expected(tree)`.
pub(super) fn assert_round_trips<F: Render + ConfigFormats>(
    cases: Vec<Case>,
    expected: impl Fn(ConfigValue) -> ConfigValue,
) {
    for (name, tree) in cases {
        let rendered = F::render(&tree).unwrap_or_else(|e| panic!("{}: {name}: {e}", F::ID));
        let parsed = parse::<F>(&rendered).unwrap_or_else(|e| panic!("{name}: {e}\n{rendered}"));

        assert_eq!(parsed, expected(tree), "{}: {name}\n{rendered}", F::ID);
    }
}

/// Asserts `F` refuses each tree at its path, for its reason, without showing its value.
pub(super) fn assert_refuses<F: Render + ConfigFormats>(cases: Vec<Refused>) {
    for case in cases {
        let error = F::render(&case.tree).expect_err(case.name);
        let message = error.to_string();

        assert_eq!(error.format(), F::ID, "{}", case.name);
        assert_eq!(error.path(), case.path, "{}", case.name);
        assert_eq!(error.kind(), case.kind, "{}", case.name);

        assert!(message.contains(F::ID.as_str()), "{}: {message}", case.name);
        assert!(
            !message.contains(&case.value_text),
            "{}: {message}",
            case.name
        );
    }
}

/// A null two tables deep, next to a secret.
pub(super) fn null_in_a_table() -> Refused {
    Refused {
        name: "null in a table",
        tree: table(vec![(
            "app",
            table(vec![("token", str("s3cr3t")), ("gap", ConfigValue::Null)]),
        )]),
        path: "app.gap",
        kind: RenderErrorKind::Null,
        value_text: "s3cr3t".to_string(),
    }
}

/// An integer outside `range` in the second table of an array.
pub(super) fn int_out_of_range(value: i128, range: &'static str) -> Refused {
    Refused {
        name: "integer out of range",
        tree: table(vec![(
            "servers",
            ConfigValue::Array(vec![
                table(vec![("port", ConfigValue::Int(1))]),
                table(vec![("port", ConfigValue::Int(value))]),
            ]),
        )]),
        path: "servers[1].port",
        kind: RenderErrorKind::IntOutOfRange { range },
        value_text: value.to_string(),
    }
}

/// A key the table holds twice, the second time with a secret.
pub(super) fn duplicate_key() -> Refused {
    Refused {
        name: "duplicate key",
        tree: table(vec![(
            "db",
            table(vec![("user", str("admin")), ("user", str("hunter2"))]),
        )]),
        path: "db.user",
        kind: RenderErrorKind::DuplicateKey,
        value_text: "hunter2".to_string(),
    }
}

/// A non-finite float in an array.
pub(super) fn non_finite(value: f64) -> Refused {
    Refused {
        name: "non-finite float",
        tree: table(vec![(
            "ratios",
            ConfigValue::Array(vec![ConfigValue::Float(0.5), ConfigValue::Float(value)]),
        )]),
        path: "ratios[1]",
        kind: RenderErrorKind::NonFiniteFloat,
        value_text: value.to_string(),
    }
}
