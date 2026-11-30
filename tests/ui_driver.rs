//! Compile-fail diagnostics of the reload drivers.

#[test]
fn the_sync_driver_rejects_an_async_target() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui_driver/*.rs");
}
