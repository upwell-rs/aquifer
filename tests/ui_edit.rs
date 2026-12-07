//! Compile-fail diagnostics of the write-back API: a format set holding a format that cannot
//! edit is no `EditSet`, and the error says how to make it one.

#![cfg(feature = "write")]

#[test]
fn a_set_with_a_format_that_cannot_edit_is_no_edit_set() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui_edit/*.rs");
}
