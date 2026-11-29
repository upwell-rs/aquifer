# Run every gate CI runs.
check: fmt-check lint test test-doc deny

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
    cargo nextest run --workspace --all-features
    cargo nextest run --workspace

# Doctests (nextest does not run them).
test-doc:
    cargo test --workspace --all-features --doc

# Licenses, advisories, bans and sources.
deny:
    cargo deny check
