//! Compile-fail diagnostics of the reload drivers.
//!
//! Without the `tokio` feature only: with it, rustc qualifies `ReloadDriver::new` in the
//! diagnostic because two drivers share the name, so the expected output differs.

#![cfg(not(feature = "tokio"))]

#[test]
fn the_sync_driver_rejects_an_async_target() {
    let cases = trybuild::TestCases::new();

    cases.compile_fail("tests/ui_driver/*.rs");
}
