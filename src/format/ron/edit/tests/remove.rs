//! Removing keys: the entry goes with its separator, and so do the lines it leaves empty.

use super::{Op, edit, remove};
use crate::format::{Document, Edit, Ron};

const LINES: &str = "(\n    a: 1,\n    b: 2,\n    c: 3,\n)\n";

#[test]
fn an_entry_on_its_own_line_goes_with_its_line() {
    assert_eq!(remove(LINES, "a"), "(\n    b: 2,\n    c: 3,\n)\n", "first");
    assert_eq!(remove(LINES, "b"), "(\n    a: 1,\n    c: 3,\n)\n", "middle");
    assert_eq!(remove(LINES, "c"), "(\n    a: 1,\n    b: 2,\n)\n", "last");
}

#[test]
fn a_last_entry_without_a_comma_takes_the_comma_before_it() {
    assert_eq!(remove("(\n    a: 1,\n    b: 2\n)", "b"), "(\n    a: 1\n)");
    assert_eq!(remove("(a: 1, b: 2)", "b"), "(a: 1)");
    assert_eq!(remove("{\"a\": 1, \"b\": 2}", "b"), "{\"a\": 1}");
}

#[test]
fn an_entry_on_a_shared_line_goes_with_the_spaces_after_it() {
    assert_eq!(remove("(a: 1, b: 2, c: 3)", "a"), "(b: 2, c: 3)", "first");
    assert_eq!(remove("(a: 1, b: 2, c: 3)", "b"), "(a: 1, c: 3)", "middle");
    assert_eq!(remove("(a: 1, b: 2, c: 3,)", "c"), "(a: 1, b: 2, )", "last");
}

#[test]
fn a_comment_after_the_entry_on_its_line_goes_with_it() {
    let text = "(\n    // about a\n    a: 1, // a's note\n    b: 2,\n)";

    assert_eq!(remove(text, "a"), "(\n    // about a\n    b: 2,\n)");
}

#[test]
fn the_only_entry_of_a_map_leaves_it_empty() {
    assert_eq!(remove("{\n    \"a\": 1,\n}", "a"), "{\n}");
    assert_eq!(remove("{ \"a\": 1 }", "a"), "{ }");
}

#[test]
fn the_only_field_of_a_struct_leaves_an_empty_map() {
    assert_eq!(remove("(\n    a: 1,\n)", "a"), "{\n}");
    assert_eq!(remove("Config(a: 1)", "a"), "{}");
    assert_eq!(
        remove(
            "(\n    server: Server(\n        port: 1,\n    ),\n)",
            "server.port"
        ),
        "(\n    server: {\n    },\n)"
    );
}

#[test]
fn a_repeated_key_loses_every_entry() {
    assert_eq!(remove("(b: 1, a: 2, a: 3)", "a"), "(b: 1)");
    assert_eq!(remove("(a: 1, b: 2, a: 3)", "a"), "(b: 2)");
    assert_eq!(remove("(\n    a: 1,\n    a: 2,\n)", "a"), "{\n}");
}

#[test]
fn a_nested_entry_is_removed_in_place() {
    let text = "Config(\n    server: (\n        host: \"h\",\n        port: 1,\n    ),\n)";

    assert_eq!(
        remove(text, "server.port"),
        "Config(\n    server: (\n        host: \"h\",\n    ),\n)"
    );
}

#[test]
fn an_absent_path_removes_nothing() {
    let cases = [
        ("(a: 1)", "b"),
        ("(a: 1)", "b.c"),
        ("(a: 1)", "a.b"),
        ("(a: (1, 2))", "a.b"),
        ("[1]", "a"),
        ("", "a"),
    ];

    for (text, path) in cases {
        let segments: Vec<&str> = path.split('.').collect();
        let mut document = Ron::open(text).expect("the document opens");

        assert!(
            !document.remove(&segments).expect("nothing to refuse"),
            "{text} {path}"
        );
        assert_eq!(document.finish().expect("the text"), text, "{text} {path}");
    }
}

#[test]
fn removing_then_adding_keeps_the_style() {
    let written = edit(
        LINES,
        &[Op::Remove("c"), Op::Set("d", crate::ConfigValue::Int(4))],
    );

    assert_eq!(written, "(\n    a: 1,\n    b: 2,\n    d: 4,\n)\n");
}
