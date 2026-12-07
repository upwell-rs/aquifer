# Run every gate CI runs.
check: fmt-check lint test features test-doc doc deny msrv package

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

# Lint and test with no features, then every non-format feature on its own, as the CI feature
# job does. The format features run only with none (here) and all of them (`just test`,
# `just lint`). A feature name applies to every workspace crate that declares it.
features:
    #!/usr/bin/env bash
    set -euo pipefail
    for feature in "" serde watch tokio dirs derive profiles zeroize write; do
        echo "--- features: ${feature:-none}"
        cargo clippy --workspace --no-default-features ${feature:+--features "$feature"} --all-targets --locked -- -D warnings
        cargo nextest run --workspace --no-default-features ${feature:+--features "$feature"} --locked
    done

# Doctests (nextest does not run them).
test-doc:
    cargo test --workspace --all-features --doc --locked

# Rustdoc with warnings denied, without features and with every feature, so a doc link to a
# feature-gated item cannot break either build.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --no-default-features
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --all-features

# Package and verify every published crate as `cargo publish` would, against each other's packages.
package:
    cargo package --workspace --locked --allow-dirty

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
