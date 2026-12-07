//! Compile-fail diagnostics of `#[config(validate)]`, which vetter's expansion reports.

#![cfg(feature = "validate")]

#[test]
fn validate_diagnostics_point_at_the_offending_input() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui_validate/*.rs");
}
