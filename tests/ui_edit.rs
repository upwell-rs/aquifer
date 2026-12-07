//! Compile-fail diagnostics of the write-back API: a format set holding a format that cannot
//! edit is no `EditSet`, the error says how to make it one, and a reloader over it has no edit
//! methods.

#![cfg(feature = "write")]

#[test]
fn a_set_with_a_format_that_cannot_edit_is_no_edit_set() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui_edit/*.rs");
}
