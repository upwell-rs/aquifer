use crate::ConfigValue;
use crate::write::same_tree;

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn str(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

#[test]
fn table_key_order_does_not_matter() {
    let read = table(vec![
        ("a", ConfigValue::Int(1)),
        ("b", table(vec![("y", str("y")), ("x", str("x"))])),
    ]);
    let expected = table(vec![
        ("b", table(vec![("x", str("x")), ("y", str("y"))])),
        ("a", ConfigValue::Int(1)),
    ]);

    assert!(same_tree(&read, &expected));
}

#[test]
fn nan_equals_nan() {
    let read = table(vec![("ratio", ConfigValue::Float(f64::NAN))]);
    let expected = table(vec![("ratio", ConfigValue::Float(f64::NAN))]);

    assert!(same_tree(&read, &expected));
    assert!(same_tree(
        &ConfigValue::Float(f64::INFINITY),
        &ConfigValue::Float(f64::INFINITY)
    ));
}

#[test]
fn any_other_difference_is_a_mismatch() {
    let expected = table(vec![
        ("port", ConfigValue::Int(8080)),
        ("hosts", ConfigValue::Array(vec![str("a"), str("b")])),
        ("theme", str("${THEME:light}")),
    ]);
    let cases = [
        (
            "an int read as a float",
            table(vec![
                ("port", ConfigValue::Float(8080.0)),
                ("hosts", ConfigValue::Array(vec![str("a"), str("b")])),
                ("theme", str("${THEME:light}")),
            ]),
        ),
        (
            "array items reordered",
            table(vec![
                ("port", ConfigValue::Int(8080)),
                ("hosts", ConfigValue::Array(vec![str("b"), str("a")])),
                ("theme", str("${THEME:light}")),
            ]),
        ),
        (
            "a placeholder read as a literal",
            table(vec![
                ("port", ConfigValue::Int(8080)),
                ("hosts", ConfigValue::Array(vec![str("a"), str("b")])),
                (
                    "theme",
                    ConfigValue::Str(crate::ConfigStr::literal("${THEME:light}")),
                ),
            ]),
        ),
        (
            "a key missing",
            table(vec![
                ("port", ConfigValue::Int(8080)),
                ("hosts", ConfigValue::Array(vec![str("a"), str("b")])),
            ]),
        ),
        (
            "a key renamed",
            table(vec![
                ("port", ConfigValue::Int(8080)),
                ("hosts", ConfigValue::Array(vec![str("a"), str("b")])),
                ("themes", str("${THEME:light}")),
            ]),
        ),
        ("a float NaN against an int", ConfigValue::Float(f64::NAN)),
    ];

    for (name, read) in cases {
        assert!(!same_tree(&read, &expected), "{name}");
    }

    assert!(!same_tree(
        &ConfigValue::Float(f64::NAN),
        &ConfigValue::Float(1.0)
    ));
}
