# Every feature but `serde-blanket`, which replaces the built-in `Codec` impls with serde's and so
# gets gates of its own (`just blanket`). The `cargo lint` alias, CI and
# `[package.metadata.docs.rs]` repeat the list; keep them in step.
gate_features := "toml,yaml,json,json5,ron,sonic-rs,float_roundtrip,profiles,watch,tokio,dirs,serde,derive,embed,validate,write,zeroize"

# Run every gate CI runs.
check: fmt-check lint test features blanket test-doc doc deny msrv package

# Format the workspace.
fmt:
    cargo fmt --all

# Fail if the workspace is not formatted.
fmt-check:
    cargo fmt --all -- --check

# Clippy with every feature but `serde-blanket`, warnings denied (the `cargo lint` alias).
lint:
    cargo lint

# nextest with every feature but `serde-blanket`, then with the default features only.
test:
    cargo nextest run --workspace --features {{gate_features}} --locked
    cargo nextest run --workspace --locked

# The `serde-blanket` build: lint, test and run the doctests with every feature, then lint and
# test with the blanket alone, as the CI blanket job does.
blanket:
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    cargo nextest run --workspace --all-features --locked
    cargo test --workspace --all-features --doc --locked
    cargo clippy --workspace --all-targets --no-default-features --features serde-blanket --locked -- -D warnings
    cargo nextest run --workspace --no-default-features --features serde-blanket --locked

# Lint and test with no features, then every non-format feature on its own, as the CI feature
# job does. The format features run only with none (here) and all of them (`just test`,
# `just lint`). A feature name applies to every workspace crate that declares it.
features:
    #!/usr/bin/env bash
    set -euo pipefail
    for feature in "" serde watch tokio dirs derive embed validate profiles zeroize write float_roundtrip; do
        echo "--- features: ${feature:-none}"
        cargo clippy --workspace --no-default-features ${feature:+--features "$feature"} --all-targets --locked -- -D warnings
        cargo nextest run --workspace --no-default-features ${feature:+--features "$feature"} --locked
    done

# Doctests (nextest does not run them), with every feature but `serde-blanket`.
test-doc:
    cargo test --workspace --features {{gate_features}} --doc --locked

# Rustdoc with warnings denied, without features and with every feature but `serde-blanket` (as
# docs.rs builds it), so a doc link to a feature-gated item cannot break either build.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --no-default-features
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked --features {{gate_features}}

# Package and verify every published crate as `cargo publish` would, against each other's packages.
package:
    cargo package --workspace --locked --allow-dirty

# Licenses, advisories, bans and sources.
deny:
    cargo deny check

# Build on the declared `rust-version` (installs that toolchain if missing), with every feature but
# `serde-blanket` and then with it, as the CI MSRV job does.
msrv:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
    rustup toolchain install "$version" --profile minimal --no-self-update
    cargo +"$version" check --workspace --features {{gate_features}} --all-targets --locked
    cargo +"$version" check --workspace --all-features --all-targets --locked
