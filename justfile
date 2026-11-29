# Run every gate CI runs.
check: fmt-check lint test test-doc deny msrv

# Format the workspace.
fmt:
    cargo fmt --all

# Fail if the workspace is not formatted.
fmt-check:
    cargo fmt --all -- --check

# Clippy with every feature, warnings denied (the `cargo lint` alias).
lint:
    cargo lint

# nextest with every feature, then with the default features only.
test:
    cargo nextest run --workspace --all-features --locked
    cargo nextest run --workspace --locked

# Doctests (nextest does not run them).
test-doc:
    cargo test --workspace --all-features --doc --locked

# Licenses, advisories, bans and sources.
deny:
    cargo deny check

# Build on the declared `rust-version` (installs that toolchain if missing), as the CI MSRV job does.
msrv:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
    rustup toolchain install "$version" --profile minimal --no-self-update
    cargo +"$version" check --workspace --all-features --all-targets --locked
