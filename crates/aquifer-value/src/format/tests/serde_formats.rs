//! JSON, JSON5, RON and sonic-rs JSON, each behind its feature: the same document in each reads
//! into the same tree.

use super::builtin::assert_syntax_error_of;
use crate::ConfigValue;
use crate::format::{Format, FormatSet};

/// The tree every format's sample document reads into.
fn expected() -> ConfigValue {
    let str = |raw: &str| ConfigValue::parsed_str(raw).expect("a valid template");

    ConfigValue::Table(vec![(
        "app".to_string(),
        ConfigValue::Table(vec![
            ("port".to_string(), ConfigValue::Int(8080)),
            ("ratio".to_string(), ConfigValue::Float(0.5)),
            ("on".to_string(), ConfigValue::Bool(true)),
            ("none".to_string(), ConfigValue::Null),
            ("url".to_string(), str("http://${host}/x")),
            (
                "tags".to_string(),
                ConfigValue::Array(vec![str("a"), ConfigValue::Int(2)]),
            ),
        ]),
    )])
}

#[cfg(any(feature = "json", feature = "sonic-rs"))]
const JSON: &str = r#"{"app": {"port": 8080, "ratio": 0.5, "on": true, "none": null,
    "url": "http://${host}/x", "tags": ["a", 2]}}"#;

#[cfg(feature = "json")]
mod json {
    use super::*;
    use crate::format::Json;

    #[test]
    fn a_json_document_reads_into_the_tree() {
        let parsed = Json::parse(JSON).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_json_syntax_error_is_a_syntax_error_of_its_format() {
        let error = Json::parse("{\"a\": ").expect_err("the document does not parse");

        assert_syntax_error_of(Json::ID, &error);
    }

    #[test]
    fn json_claims_the_json_extension() {
        assert_eq!(Json::ID.as_str(), "json");
        assert_eq!(Json::extensions(), ["json"]);
    }
}

#[cfg(feature = "json5")]
mod json5 {
    use super::*;
    use crate::format::Json5;

    #[test]
    fn a_json5_document_reads_into_the_tree() {
        let document = "// comment\n{app: {port: 8080, ratio: .5, on: true, none: null,\n\
                        url: 'http://${host}/x', tags: ['a', 2,],},}";

        let parsed = Json5::parse(document).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_json5_syntax_error_is_a_syntax_error_of_its_format() {
        let error = Json5::parse("{a: ").expect_err("the document does not parse");

        assert_syntax_error_of(Json5::ID, &error);
    }

    #[test]
    fn json5_claims_the_json5_extension() {
        assert_eq!(Json5::ID.as_str(), "json5");
        assert_eq!(Json5::extensions(), ["json5"]);
    }
}

#[cfg(feature = "ron")]
mod ron {
    use super::*;
    use crate::format::Ron;

    #[test]
    fn a_ron_document_reads_into_the_tree() {
        let document = r#"(app: (port: 8080, ratio: 0.5, on: true, none: None,
            url: "http://${host}/x", tags: ["a", 2]))"#;

        let parsed = Ron::parse(document).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_ron_map_key_reads_as_its_text() {
        let parsed = Ron::parse("{1: 'a', -1: 'n', 1.5: 'f', 'k': 'k', true: 'b', \"c\": 'c'}")
            .expect("the document parses");

        let ConfigValue::Table(entries) = parsed else {
            panic!("a map reads as a table: {parsed:?}");
        };
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["1", "-1", "1.5", "k", "true", "c"]);
    }

    #[test]
    fn a_ron_syntax_error_is_a_syntax_error_of_its_format() {
        let error = Ron::parse("(a: ").expect_err("the document does not parse");

        assert_syntax_error_of(Ron::ID, &error);
    }

    #[test]
    fn ron_claims_the_ron_extension() {
        assert_eq!(Ron::ID.as_str(), "ron");
        assert_eq!(Ron::extensions(), ["ron"]);
    }
}

#[cfg(feature = "sonic-rs")]
mod sonic {
    use super::*;
    use crate::format::SonicJson;

    #[test]
    fn a_json_document_reads_into_the_tree_with_sonic() {
        let parsed = SonicJson::parse(JSON).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_sonic_syntax_error_is_a_syntax_error_of_its_format() {
        let error = SonicJson::parse("{\"a\": ").expect_err("the document does not parse");

        assert_syntax_error_of(SonicJson::ID, &error);
    }

    #[test]
    fn sonic_claims_the_json_extension() {
        assert_eq!(SonicJson::ID.as_str(), "sonic-json");
        assert_eq!(SonicJson::extensions(), ["json"]);
    }
}

/// With both JSON features on, `Enabled` parses `.json` with `sonic-rs`: the syntax error a
/// broken file reports comes from `sonic-rs`.
#[cfg(all(feature = "json", feature = "sonic-rs"))]
#[test]
fn enabled_parses_json_with_sonic_when_both_are_on() {
    let parsed =
        crate::format::Enabled::parse_by_extension("json", "{\"a\": ").expect("`.json` is claimed");

    assert_syntax_error_of(
        crate::format::SonicJson::ID,
        &parsed.expect_err("the document does not parse"),
    );
}
