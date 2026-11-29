# Workspace shell — design

Approved 2026-11-29. Tracks the first step of aquifer#11.

## Intent

Give aquifer the workspace conventions upwell already runs on, so the design issues
(aquifer#1–#15) land on a working gate. No code changes; the #11 crate layout grows one
companion crate at a time as the issues that need it land.

## Approaches

- **A. Shell only (picked).** Conventions, tooling and CI; code stays as extracted.
- B. Shell plus quarantining the upwell-coupled layer into a temporary crate. Rejected: it is
  aquifer#1 under another name and a large diff.
- C. Full #11 layout with empty companion stubs. Rejected: empty crates fix names that the
  layer/source/plan design (#3) may still change.

## Decisions

- **The main crate lives at the repository root** (owner's call). The root `Cargo.toml` is both
  `[workspace]` and the `aquifer` package; `members = ["."]`, gaining `"crates/*"` with the first companion crate (Cargo rejects a glob over a missing directory). Companion crates go in
  `crates/<name>` (e.g. `crates/aquifer-toml`) as they are created. Files move with `git mv`
  so `git log --follow` keeps working.
- `version` and `rust-version` are workspace-inherited. `rust-version` is **1.91**: the
  dependency floor is 1.85, but the transitional `upwell-core` needs const `TypeId::of`; a CI MSRV job
  builds on it. Revisit after aquifer#1.
- `.cargo/config.toml` alias `lint` is the clippy gate (with `--locked`), and CI runs the alias itself, so
  local and CI lint cannot drift.
- `justfile` recipes: `fmt`, `lint`, `test`, `test-doc`, `deny`, `msrv`, `check` (all of them, matching CI).
- `mise.toml` + `.env.example` load the commit identity, as in upwell.
- `CLAUDE.md` and `AGENTS.md` carry upwell's delivery rules plus aquifer rules: features only
  add API, heavy dependencies go to companion crates, no new `upwell-*` dependencies.
- `deny.toml`: licenses, advisories, bans (no `openssl`).
- CI gains `deny` and `msrv` jobs.
- The project `.claude/settings.json` (rustsmith plugins) is committed.

## Non-goals

Companion crates, the `cargo-hack` feature matrix, release-plz, the aquifer#15 design note.
