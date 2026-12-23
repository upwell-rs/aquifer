//! The JSON family keeps comments, key order and layout through an edit.

use super::{Op, edited, set_error, str};
use crate::ConfigValue;
use crate::format::{ConfigFormats, Edit, RenderErrorKind};
use crate::write::WriteErrorKind;

const JSON: &str = r#"{
  "name": "app",
  "port": 8080,
  "server": {
    "host": "localhost",
    "inline": { "a": 1 }
  },
  "hosts": ["a", "b"]
}
"#;

const JSON5: &str = r#"// Settings for the app.
{
  name: 'app', // the name
  port: 8080,
  server: {
    host: 'localhost',
  },
  ratio: Infinity,
}
"#;

/// What every strict JSON format's editor keeps, for `Json` and `SonicJson`.
fn assert_preserves_strict_json<F: Edit + ConfigFormats>() {
    let set = edited::<F>(JSON, vec![Op::Set("server.host", str("example.org"))]);
    let added = edited::<F>(
        JSON,
        vec![
            Op::Set("debug", ConfigValue::Bool(true)),
            Op::Set("logging.level.root", str("debug")),
        ],
    );
    let removed = edited::<F>(JSON, vec![Op::Remove("name"), Op::Remove("hosts")]);

    assert_eq!(set, JSON.replace("\"localhost\"", "\"example.org\""));
    assert_eq!(
        added,
        JSON.replace(
            "  \"hosts\": [\"a\", \"b\"]\n",
            "  \"hosts\": [\"a\", \"b\"],\n  \"debug\": true,\n  \"logging\": {\n    \"level\": {\n      \"root\": \"debug\"\n    }\n  }\n",
        )
    );
    assert_eq!(
        removed,
        "{\n  \"port\": 8080,\n  \"server\": {\n    \"host\": \"localhost\",\n    \"inline\": { \"a\": 1 }\n  }\n}\n"
    );
}

/// What every strict JSON format's editor refuses: JSON5 syntax, a path through a non-object,
/// and what the format cannot write.
fn assert_stays_strict_json<F: Edit + ConfigFormats>() {
    let not_a_table = set_error::<F>(JSON, "hosts.first", &str("x"));
    let root = set_error::<F>("[1]", "a", &str("x"));
    let nan = set_error::<F>(JSON, "ratio", &ConfigValue::Float(f64::NAN));

    assert!(F::open("{ \"a\": 1, // a comment\n}").is_err(), "{}", F::ID);
    assert!(F::open("{ a: 1 }").is_err(), "{}", F::ID);
    assert!(matches!(
        not_a_table.kind(),
        WriteErrorKind::NotATable { at, .. } if at == "hosts"
    ));
    assert!(matches!(
        root.kind(),
        WriteErrorKind::NotATable { at, .. } if at.is_empty()
    ));
    assert!(matches!(
        nan.kind(),
        WriteErrorKind::Render(error)
            if error.path() == "ratio" && error.kind() == RenderErrorKind::NonFiniteFloat
    ));
}

#[cfg(feature = "json")]
#[test]
fn json_keeps_its_layout_and_stays_strict() {
    assert_preserves_strict_json::<crate::Json>();
    assert_stays_strict_json::<crate::Json>();
}

#[cfg(feature = "sonic-rs")]
#[test]
fn sonic_json_keeps_its_layout_and_stays_strict() {
    assert_preserves_strict_json::<crate::SonicJson>();
    assert_stays_strict_json::<crate::SonicJson>();
}

#[cfg(feature = "json")]
#[test]
fn a_one_line_object_is_spread_over_lines_to_take_a_key() {
    let written = edited::<crate::Json>(
        JSON,
        vec![Op::Set("server.inline.b", ConfigValue::Float(1.5))],
    );

    assert_eq!(
        written,
        JSON.replace(
            "\"inline\": { \"a\": 1 }",
            "\"inline\": {\n      \"a\": 1,\n      \"b\": 1.5\n    }",
        )
    );
}

#[cfg(feature = "json")]
#[test]
fn an_empty_text_is_a_new_json_document() {
    let written = edited::<crate::Json>(
        " \n",
        vec![
            Op::Set("server.port", ConfigValue::Int(8080)),
            Op::Set("ratio", ConfigValue::Float(2.0)),
        ],
    );

    assert_eq!(
        written.trim(),
        "{\n  \"server\": {\n    \"port\": 8080\n  },\n  \"ratio\": 2.0\n}"
    );
}

#[cfg(feature = "json5")]
mod json5 {
    //! Preserving edits of JSON5.

    use super::*;
    use crate::Json5;

    #[test]
    fn comments_unquoted_keys_and_trailing_commas_survive() {
        let written = edited::<Json5>(
            JSON5,
            vec![
                Op::Set("server.host", str("example.org")),
                Op::Set("ratio", ConfigValue::Float(f64::NEG_INFINITY)),
            ],
        );

        assert_eq!(
            written,
            JSON5
                .replace("host: 'localhost'", "host: \"example.org\"")
                .replace("ratio: Infinity", "ratio: -Infinity")
        );
    }

    #[test]
    fn a_new_key_is_written_like_its_siblings() {
        let written = edited::<Json5>(
            JSON5,
            vec![
                Op::Set("debug", ConfigValue::Bool(true)),
                Op::Set("logging.level.root", str("debug")),
            ],
        );

        assert_eq!(
            written,
            JSON5.replace(
                "  ratio: Infinity,\n",
                "  ratio: Infinity,\n  debug: true,\n  logging: {\n    level: {\n      root: \"debug\",\n    },\n  },\n",
            )
        );
    }

    #[test]
    fn a_single_quoted_object_gets_single_quoted_keys() {
        let text = "{ 'a': 1 }";
        let written = edited::<Json5>(text, vec![Op::Set("my-key", ConfigValue::Int(2))]);

        assert_eq!(written, "{\n  'a': 1,\n  'my-key': 2\n}");
    }

    #[test]
    fn a_key_that_is_not_an_identifier_keeps_its_quotes() {
        let written = edited::<Json5>(JSON5, vec![Op::Set("my-key", ConfigValue::Int(1))]);

        assert!(written.contains("  \"my-key\": 1,\n"), "{written}");
    }

    #[test]
    fn a_removed_key_takes_its_comma_and_comment() {
        let written = edited::<Json5>(JSON5, vec![Op::Remove("name"), Op::Remove("ratio")]);

        assert_eq!(
            written,
            JSON5
                .replace("  name: 'app', // the name\n", "")
                .replace("  ratio: Infinity,\n", "")
        );
    }

    #[test]
    fn a_float_with_no_fraction_is_refused_as_render_does() {
        let error = set_error::<Json5>(JSON5, "ratio", &ConfigValue::Float(2.0));

        assert!(
            matches!(
                error.kind(),
                WriteErrorKind::Render(error)
                    if error.path() == "ratio"
                        && matches!(error.kind(), RenderErrorKind::Unsupported(_))
            ),
            "{error:?}"
        );
    }
}
