# Workspace shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the `aquifer` crate to the repository root and add upwell's workspace conventions.

**Architecture:** Root `Cargo.toml` = `[workspace]` + `aquifer` package; companions later in `crates/*`. Tooling is config files only; no Rust source changes.

**Tech Stack:** Cargo, just, mise, cargo-deny, cargo-nextest, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-11-29-workspace-shell-design.md`

## Global Constraints

- No Rust source edits; every file move is a `git mv`.
- `members = ["."]` (`"crates/*"` arrives with the first companion crate); `rust-version = "1.91"` (dependency floor 1.85, raised by `upwell-core`).
- No new dependencies.
- Commit through `mise exec -- git` once `mise.toml` exists.

## Review Focus

- With no `crates/` directory, `members = ["."]` must keep `cargo metadata` working (verified in Task 1).
- `cargo package --list` must not ship `.claude/`, `docs/`, `.github/` (Task 1 `exclude`).
- `git log --follow src/managed/source.rs` still reaches 2026-06-23 (Task 1).
- The MSRV job must build with the declared `rust-version`, not just stable (Task 3).
- `cargo deny check` must pass on the current tree before CI enforces it (Task 3).

---

### Task 1: Root crate

**Files:** move `crates/aquifer/{src,tests,README.md,CHANGELOG.md}` to the root; merge `crates/aquifer/Cargo.toml` into `Cargo.toml`.

- [ ] `git mv` each path; fold the package's README content into the root README.
- [ ] Root manifest: `[package]` takes the existing fields plus `exclude = ["/.claude/", "/docs/", "/.github/"]`; `[workspace] members = ["."]`; `version`/`rust-version` in `[workspace.package]`.
- [ ] Verify: `cargo nextest run --workspace --all-features` → 54 passed; `git log --follow --oneline src/managed/source.rs | tail -1` → `Add configuration system and application directories`; `cargo package --list --allow-dirty` lists no `.claude`/`docs`/`.github` paths.
- [ ] Commit `refactor: move the aquifer crate to the workspace root`.

### Task 2: Local tooling and agent docs

**Files:** create `.cargo/config.toml`, `justfile`, `mise.toml`, `.env.example`, `CLAUDE.md`, `AGENTS.md`; add `.claude/settings.json`.

- [ ] `.cargo/config.toml`: `[alias] lint = "clippy --workspace --all-targets --all-features -- -D warnings"`.
- [ ] `justfile`: `fmt`, `lint` (`cargo lint`), `test` (nextest all features, then default features), `test-doc`, `deny`, `check` = fmt-check + lint + test + test-doc + deny.
- [ ] `mise.toml` / `.env.example` mirror upwell's (identity variables only, placeholders).
- [ ] `CLAUDE.md` = `AGENTS.md`: upwell's delivery workflow and gates, with `just check` as the gate, plus the three aquifer rules from the spec.
- [ ] Verify: `just check` runs every gate (deny may fail until Task 3).
- [ ] Commit `chore: add workspace tooling, agent docs and project plugins`.

### Task 3: deny and CI

**Files:** create `deny.toml`; modify `.github/workflows/ci.yaml`.

- [ ] `deny.toml`: advisories on; licenses allow-list = the licenses currently in the tree; `bans.deny = [{ name = "openssl" }, { name = "openssl-sys" }]`; git sources allowed only for `https://github.com/upwell-rs/upwell`.
- [ ] CI: `deny` job (`EmbarkStudios/cargo-deny-action@v2`), `msrv` job (toolchain read from `rust-version` in Cargo.toml, `cargo check --workspace --all-features --all-targets --locked`).
- [ ] Find the real MSRV: `cargo +1.85 check --all-features`; raise to the lowest passing version and set `rust-version` to it.
- [ ] Verify: `just check` passes in full.
- [ ] Commit `ci: add cargo-deny and MSRV jobs`; push; open the PR; CI green.
