//! `ConfigReader`'s accessors, cursors and errors, and the raw `ConfigValue` codec.

use super::{arr, int, read, s, table};
#[cfg(not(feature = "serde-blanket"))]
use crate::{Codec, ResolverChain};
use crate::{ConfigValue, NodeKind, TemplateError, TemplateErrorKind};

fn kind(error: &TemplateError) -> &TemplateErrorKind {
    match error {
        TemplateError::Bare(kind) => kind,
        TemplateError::At { kind, .. } => kind,
    }
}

fn path(error: &TemplateError) -> Option<&str> {
    match error {
        TemplateError::At { path, .. } => Some(path),
        TemplateError::Bare(_) => None,
    }
}

#[test]
fn kind_and_is_null_resolve_nothing() {
    let cases = [
        (ConfigValue::Null, NodeKind::Null),
        (ConfigValue::Bool(true), NodeKind::Bool),
        (int(1), NodeKind::Int),
        (ConfigValue::Float(1.0), NodeKind::Float),
        (s("${MISSING}"), NodeKind::Str),
        (arr([]), NodeKind::Seq),
        (table([]), NodeKind::Map),
    ];

    for (node, expected) in cases {
        let (observed, resolved) = read(&node, |reader| Ok((reader.kind(), reader.is_null())));

        let (found, is_null) = observed.expect("reads without resolving");
        assert_eq!(found, expected);
        assert_eq!(is_null, expected == NodeKind::Null);
        assert!(resolved.is_empty(), "{expected:?} resolved a placeholder");
    }
}

#[test]
fn a_full_placeholder_takes_the_type_the_accessor_asks_for() {
    let full = s("${PORT}");

    let (as_int, _) = read(&full, |reader| reader.int::<u16>());
    let (as_float, _) = read(&full, |reader| reader.float());
    let (as_str, _) = read(&full, |reader| reader.str());
    let (as_bool, _) = read(&full, |reader| reader.bool());

    assert_eq!(as_int.expect("an integer"), 8080);
    assert_eq!(as_float.expect("a float"), 8080.0);
    assert_eq!(as_str.expect("a string"), "8080");
    let error = as_bool.expect_err("not a bool");
    assert!(
        matches!(kind(&error), TemplateErrorKind::ParseAs { target: "bool" }),
        "{error:?}"
    );
}

#[test]
fn a_templated_leaf_reads_only_as_a_string() {
    let templated = s("${PORT}${PORT}");

    let (as_str, _) = read(&templated, |reader| reader.str());
    let (as_int, _) = read(&templated, |reader| reader.int::<u64>());

    assert_eq!(as_str.expect("a string"), "80808080");
    let error = as_int.expect_err("templated text is not an integer");
    assert!(
        matches!(
            kind(&error),
            TemplateErrorKind::PartialInNonString { target: "u64" }
        ),
        "{error:?}"
    );
}

#[test]
fn int_narrows_and_names_the_target_type() {
    let (narrowed, _) = read(&int(300), |reader| reader.int::<u8>());

    let error = narrowed.expect_err("300 is out of range for u8");
    assert!(
        matches!(kind(&error), TemplateErrorKind::OutOfRange { target: "u8" }),
        "{error:?}"
    );
}

#[test]
fn get_reads_a_field_or_its_absent_value() {
    let tree = table([("outer", table([("port", s("${PORT}"))]))]);

    let (port, _) = read(&tree, |mut reader| {
        let mut outer = reader.field("outer").expect("outer is present");

        outer.get::<u16>("port")
    });
    let (optional, _) = read(&tree, |mut reader| reader.get::<Option<u16>>("absent"));
    let (required, _) = read(&tree, |mut reader| {
        let mut outer = reader.field("outer").expect("outer is present");

        outer.get::<u16>("absent")
    });

    assert_eq!(port.expect("present"), 8080);
    assert_eq!(optional.expect("absent Option reads None"), None);
    let error = required.expect_err("an absent u16 is missing");
    assert!(
        matches!(kind(&error), TemplateErrorKind::Missing),
        "{error:?}"
    );
    assert_eq!(path(&error), Some("outer.absent"));
}

#[test]
fn field_and_get_on_a_node_that_is_not_a_table() {
    let (field, _) = read(&int(1), |mut reader| Ok(reader.field("port").is_none()));
    let (get, _) = read(&int(1), |mut reader| reader.get::<Option<u16>>("port"));

    assert!(field.expect("no error"), "a scalar has no fields");
    let error = get.expect_err("a scalar is not a table");
    assert!(
        matches!(
            kind(&error),
            TemplateErrorKind::TypeMismatch {
                expected: "table",
                found: "integer"
            }
        ),
        "{error:?}"
    );
}

#[test]
fn cursors_lend_children_with_their_paths() {
    let tree = table([
        ("list", arr([int(1), s("${NAME}")])),
        ("map", table([("b", int(2)), ("a", int(1))])),
    ]);

    let (seen, _) = read(&tree, |mut reader| {
        let mut seen = Vec::new();
        let mut seq = reader.field("list").expect("list").seq()?;

        seen.push(format!("remaining {}", seq.remaining()));

        while let Some(element) = seq.next() {
            seen.push(element.path().to_string());
        }

        let mut map = reader.field("map").expect("map").map()?;

        while let Some((key, value)) = map.next() {
            seen.push(format!("{key} at {}", value.path()));
        }

        seen.push(format!("remaining {}", map.remaining()));

        Ok(seen)
    });

    assert_eq!(
        seen.expect("walks"),
        [
            "remaining 2",
            "list[0]",
            "list[1]",
            "b at map.b",
            "a at map.a",
            "remaining 0"
        ]
    );
}

#[test]
fn errors_carry_the_path_except_at_the_root() {
    let tree = table([("port", s("x"))]);

    let (root, _) = read(&tree, |reader| Ok(reader.mismatch("array")));
    let (child, _) = read(&tree, |mut reader| {
        let port = reader.field("port").expect("port");

        Ok(port.error(TemplateErrorKind::Missing))
    });

    let root = root.expect("an error value");
    let child = child.expect("an error value");
    assert_eq!(path(&root), None);
    assert_eq!(root.to_string(), "expected array, found table");
    assert_eq!(path(&child), Some("port"));
}

#[cfg(not(feature = "serde-blanket"))]
#[test]
fn config_value_decodes_the_raw_unresolved_subtree() {
    let tree = table([("secret", s("${MISSING}"))]);

    let (raw, resolved) = read(&tree, ConfigValue::decode);
    let absent = ConfigValue::absent::<ResolverChain>("x");

    assert_eq!(raw.expect("nothing is resolved"), tree);
    assert!(resolved.is_empty());
    let error = absent.expect_err("an absent ConfigValue is missing");
    assert!(
        matches!(kind(&error), TemplateErrorKind::Missing),
        "{error:?}"
    );
}
