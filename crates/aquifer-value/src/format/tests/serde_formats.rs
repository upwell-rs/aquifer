//! JSON, JSON5, RON and sonic-rs JSON, each behind its feature: the same document in each reads
//! into the same tree.

use super::builtin::assert_syntax_error_of;
use crate::ConfigValue;
use crate::format::{Format, extensions, parse};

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
    //! Reading JSON.

    use super::*;
    use crate::format::Json;

    #[test]
    fn a_json_document_reads_into_the_tree() {
        let parsed = parse::<Json>(JSON).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_json_syntax_error_is_a_syntax_error_of_its_format() {
        let error = parse::<Json>("{\"a\": ").expect_err("the document does not parse");

        assert_syntax_error_of(Json::ID, &error);
    }

    #[test]
    fn json_claims_the_json_extension() {
        assert_eq!(Json::ID.as_str(), "json");
        assert_eq!(extensions::<Json>(), ["json"]);
    }
}

#[cfg(feature = "json5")]
mod json5 {
    //! Reading JSON5.

    use super::*;
    use crate::format::Json5;

    #[test]
    fn a_json5_document_reads_into_the_tree() {
        let document = "// comment\n{app: {port: 8080, ratio: .5, on: true, none: null,\n\
                        url: 'http://${host}/x', tags: ['a', 2,],},}";

        let parsed = parse::<Json5>(document).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_json5_syntax_error_is_a_syntax_error_of_its_format() {
        let error = parse::<Json5>("{a: ").expect_err("the document does not parse");

        assert_syntax_error_of(Json5::ID, &error);
    }

    #[test]
    fn json5_claims_the_json5_and_json_extensions() {
        assert_eq!(Json5::ID.as_str(), "json5");
        assert_eq!(extensions::<Json5>(), ["json5", "json"]);
    }
}

#[cfg(feature = "ron")]
mod ron {
    //! Reading RON.

    use super::*;
    use crate::format::Ron;

    #[test]
    fn a_ron_document_reads_into_the_tree() {
        let document = r#"(app: (port: 8080, ratio: 0.5, on: true, none: None,
            url: "http://${host}/x", tags: ["a", 2]))"#;

        let parsed = parse::<Ron>(document).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_ron_map_key_reads_as_its_text() {
        let parsed = parse::<Ron>("{1: 'a', -1: 'n', 1.5: 'f', 'k': 'k', true: 'b', \"c\": 'c'}")
            .expect("the document parses");

        let ConfigValue::Table(entries) = parsed else {
            panic!("a map reads as a table: {parsed:?}");
        };
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["1", "-1", "1.5", "k", "true", "c"]);
    }

    #[test]
    fn a_ron_syntax_error_is_a_syntax_error_of_its_format() {
        let error = parse::<Ron>("(a: ").expect_err("the document does not parse");

        assert_syntax_error_of(Ron::ID, &error);
    }

    #[test]
    fn ron_claims_the_ron_extension() {
        assert_eq!(Ron::ID.as_str(), "ron");
        assert_eq!(extensions::<Ron>(), ["ron"]);
    }
}

#[cfg(feature = "sonic-rs")]
mod sonic {
    //! Reading JSON through `sonic-rs`.

    use super::*;
    use crate::format::SonicJson;

    #[test]
    fn a_json_document_reads_into_the_tree_with_sonic() {
        let parsed = parse::<SonicJson>(JSON).expect("the document parses");

        assert_eq!(parsed, expected());
    }

    #[test]
    fn a_sonic_syntax_error_is_a_syntax_error_of_its_format() {
        let error = parse::<SonicJson>("{\"a\": ").expect_err("the document does not parse");

        assert_syntax_error_of(SonicJson::ID, &error);
    }

    #[test]
    fn sonic_claims_the_json_extension() {
        assert_eq!(SonicJson::ID.as_str(), "sonic-json");
        assert_eq!(extensions::<SonicJson>(), ["json"]);
    }
}

/// Without `json5`, `.json` files parse with `sonic-rs` when both JSON features are on: the
/// syntax error a broken file reports comes from `sonic-rs`.
#[cfg(all(feature = "json", feature = "sonic-rs"))]
#[test]
fn sonic_ahead_of_json_parses_json() {
    use crate::format::{Cons, Json, SonicJson, parse_by_extension, writer_by_extension};

    type Set = Cons<SonicJson, Json>;

    let parsed = parse_by_extension::<Set>("json", "{\"a\": ").expect("`.json` is claimed");

    assert_syntax_error_of(
        SonicJson::ID,
        &parsed.expect_err("the document does not parse"),
    );
    assert_eq!(writer_by_extension::<Set>("json"), Some(SonicJson::ID));
}

/// `Json5` reads `.json` files wherever it stands in `Enabled`, and the strict formats write
/// them.
#[cfg(all(feature = "json", feature = "json5", feature = "sonic-rs"))]
#[test]
fn enabled_reads_json_with_json5_and_writes_it_with_sonic() {
    use crate::format::{Enabled, Json5, SonicJson, parse_by_extension, writer_by_extension};

    let lenient = parse_by_extension::<Enabled>("json", "{a: 1, /* note */}");
    let broken = parse_by_extension::<Enabled>("json", "{\"a\": ").expect("`.json` is claimed");

    assert_eq!(
        lenient
            .expect("`.json` is claimed")
            .expect("JSON5 syntax reads"),
        ConfigValue::Table(vec![("a".to_string(), ConfigValue::Int(1))])
    );
    assert_syntax_error_of(Json5::ID, &broken.expect_err("the document does not parse"));
    assert_eq!(writer_by_extension::<Enabled>("json"), Some(SonicJson::ID));
}
