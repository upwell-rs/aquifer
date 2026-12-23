//! Shapes a format has and the shared tree does not: tables with a sequence or a map for a key,
//! TOML datetimes and YAML tags.

#[cfg(any(feature = "toml", feature = "yaml"))]
use super::reads;
#[cfg(feature = "toml")]
use crate::ConfigValue;

/// Asserts `F` rejects `document`, whose table at `t.inner` has a key holding a planted value,
/// with an error that names the table and quotes nothing of the key.
#[cfg(any(feature = "yaml", feature = "ron"))]
fn assert_names_the_table<F: crate::format::Format + crate::format::ConfigFormats>(document: &str) {
    use super::syntax::PLANTED;

    let error = crate::format::parse::<F>(&document.replace('@', PLANTED))
        .expect_err("a table key is no scalar");

    assert_eq!(error.key(), Some("t.inner"), "{document}");
    assert_eq!(
        error.to_string(),
        "at 't.inner': a table key is a sequence or a map, not a scalar"
    );
    assert!(!format!("{error:?}").contains(PLANTED), "{error:?}");
}

#[cfg(feature = "toml")]
fn string(text: &str) -> ConfigValue {
    ConfigValue::parsed_str(text).expect("a literal")
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_sequence_or_map_key_names_its_table() {
    for document in [
        "t:\n  inner:\n    ? [a, '@']\n    : 1\n    b: 2\n",
        "t:\n  inner:\n    ? {a: '@'}\n    : 1\n    b: 2\n",
    ] {
        assert_names_the_table::<crate::format::Yaml>(document);
    }
}

#[cfg(feature = "ron")]
#[test]
fn a_ron_sequence_or_map_key_names_its_table() {
    for document in [
        "(t: (inner: {[\"a\", \"@\"]: 1, \"b\": 2}))",
        "(t: (inner: {{\"a\": \"@\"}: 1, \"b\": 2}))",
    ] {
        assert_names_the_table::<crate::format::Ron>(document);
    }
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_datetime_reads_as_its_string() {
    let parsed = reads::<crate::format::Toml>(
        "at = 2026-12-23T10:20:30Z\nlist = [2026-12-23, 10:20:30]\n[a.b]\nat = 2026-12-23T10:20:30\n",
    );

    assert_eq!(parsed.get_path("at"), Some(&string("2026-12-23T10:20:30Z")));
    assert_eq!(
        parsed.get_path("list"),
        Some(&ConfigValue::Array(vec![
            string("2026-12-23"),
            string("10:20:30")
        ]))
    );
    assert_eq!(
        parsed.get_path("a.b.at"),
        Some(&string("2026-12-23T10:20:30"))
    );
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_tag_is_dropped_from_a_value_and_a_key() {
    use crate::format::Yaml;

    for (tagged, plain) in [
        ("a: !name x", "a: x"),
        ("a: !name [1, two]", "a: [1, two]"),
        ("a: !name {b: 1, c: !name x}", "a: {b: 1, c: x}"),
        ("!name a: 1", "a: 1"),
    ] {
        assert_eq!(reads::<Yaml>(tagged), reads::<Yaml>(plain), "{tagged}");
    }
}
