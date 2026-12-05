use super::*;

const POOL: DefaultSpec = DefaultSpec::Fields(&[FieldDefault::Template {
    key: "pool",
    template: "4",
}]);

const fn section(key: &'static str, spec: &'static DefaultSpec, optional: bool) -> FieldDefault {
    FieldDefault::Nested {
        key,
        spec,
        optional,
    }
}

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn literal(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a literal parses")
}

fn filled(spec: DefaultSpec, mut tree: ConfigValue) -> ConfigValue {
    spec.fill_missing(&mut tree).expect("fill defaults");

    tree
}

#[test]
fn an_absent_section_is_created_and_filled() {
    const APP: DefaultSpec = DefaultSpec::Fields(&[section("database", &POOL, false)]);

    let tree = filled(APP, table(vec![]));

    assert_eq!(
        tree,
        table(vec![("database", table(vec![("pool", literal("4"))]))])
    );
}

#[test]
fn an_absent_section_without_defaults_becomes_an_empty_table() {
    const NONE: DefaultSpec = DefaultSpec::None;
    const APP: DefaultSpec = DefaultSpec::Fields(&[section("cache", &NONE, false)]);

    let tree = filled(APP, table(vec![]));

    assert_eq!(tree, table(vec![("cache", table(vec![]))]));
}

#[test]
fn an_optional_section_is_filled_only_when_present() {
    const APP: DefaultSpec = DefaultSpec::Fields(&[section("database", &POOL, true)]);

    let absent = filled(APP, table(vec![]));
    let present = filled(APP, table(vec![("database", table(vec![]))]));

    assert_eq!(absent, table(vec![]));
    assert_eq!(
        present,
        table(vec![("database", table(vec![("pool", literal("4"))]))])
    );
}

#[test]
fn a_present_section_keeps_its_values() {
    const APP: DefaultSpec = DefaultSpec::Fields(&[section("database", &POOL, false)]);
    let file = table(vec![("database", table(vec![("pool", literal("16"))]))]);

    let tree = filled(APP, file.clone());

    assert_eq!(tree, file);
}

#[test]
fn sections_nest_recursively() {
    const DATABASE: DefaultSpec = DefaultSpec::Fields(&[section("pool", &POOL, false)]);
    const APP: DefaultSpec = DefaultSpec::Fields(&[section("database", &DATABASE, false)]);

    let tree = filled(APP, table(vec![]));

    assert_eq!(
        tree.get_path("database.pool.pool"),
        Some(&literal("4")),
        "{tree:?}"
    );
}

#[test]
fn a_section_in_an_internally_tagged_variant_gets_typed_scalars() {
    const STORAGE: DefaultSpec = DefaultSpec::Variants {
        tagging: EnumTag::Internal { tag: "kind" },
        default: Some(("disk", false)),
        fields: &[("disk", &[section("database", &POOL, false)])],
    };

    let tree = filled(STORAGE, table(vec![]));

    assert_eq!(tree.get_path("database.pool"), Some(&ConfigValue::Int(4)));
}

#[test]
fn a_field_default_reports_its_key() {
    let template = FieldDefault::Template {
        key: "port",
        template: "80",
    };

    assert_eq!(template.key(), "port");
    assert_eq!(section("database", &POOL, true).key(), "database");
}
