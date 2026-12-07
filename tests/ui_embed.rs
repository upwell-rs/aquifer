//! Compile-fail diagnostics of `aquifer::defaults!`, each on the path or the named format.
//!
//! Under trybuild, `CARGO_MANIFEST_DIR` is a project trybuild generates inside the target
//! directory, which moves with `CARGO_TARGET_DIR`, so no case reads a real file: the cases are
//! those whose message doesn't depend on that directory. Syntax and placeholder errors, which
//! need a file, are covered by `aquifer-macros`' unit tests of the expansion.

#![cfg(all(feature = "embed", feature = "toml"))]

#[test]
fn defaults_diagnostics_point_at_the_path() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui_embed/*.rs");
}
