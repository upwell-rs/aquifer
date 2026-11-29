#![cfg(all(feature = "derive", feature = "toml"))]

#[test]
fn derive_diagnostics_point_at_the_offending_input() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui/*.rs");
}
