#![cfg(all(feature = "derive", feature = "toml"))]

#[test]
fn derive_diagnostics_point_at_the_offending_input() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui/*.rs");
}

/// `codec = manual` leaves `Codec` to the author; `serde-blanket` rejects it and puts every
/// `Deserialize` type's `Codec` in serde's hands, so the cases differ with the feature.
#[test]
fn codec_diagnostics_follow_the_blanket_feature() {
    let cases = trybuild::TestCases::new();

    if cfg!(feature = "serde-blanket") {
        cases.compile_fail("tests/ui_blanket/*.rs");
    } else {
        cases.compile_fail("tests/ui_manual/*.rs");
    }
}
