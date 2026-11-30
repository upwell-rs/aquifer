//! Regression baseline (aquifer#13): today's loading and reload behaviour, as tables.
//!
//! Only [`harness`] names the current API. A behaviour change must show up as an edited row
//! in the same pull request.

// The harness loads through `ProfilePlan`, as upwell's adapter does.
#![cfg(all(feature = "toml", feature = "profiles"))]

mod harness;
mod precedence;
mod reload;
mod sources;

use harness::{Fixture, Formats, int, load_dir, table};

#[test]
fn harness_reads_a_single_base_file() {
    let fixture = Fixture::with(&[("application.toml", "[server]\nport = 8080\n")]);

    let loaded = load_dir(&fixture, Formats::Toml, None, &[]);

    assert_eq!(
        loaded,
        Ok(table(&[("server", table(&[("port", int(8080))]))]))
    );
}
