# Application directories Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `Directories<L: Layout>` with `Native`, `Xdg` and `Rooted` layouts and a ported `ensure`.

**Architecture:** New `src/dirs/` module behind the default-on `dirs` feature; layouts are
types, `Directories` resolves every path once and hands out `DirectoriesResolver` entries.

**Tech Stack:** Rust 2024, etcetera 0.11, libc (unix), windows-sys 0.61 (windows).

**Spec:** `docs/superpowers/specs/2026-11-29-directories-design.md`

## Global Constraints

- MSRV 1.91; `just check` green with all and default features; features only add API.
- Dependencies limited to `etcetera`, `libc`, `windows-sys` (owner-approved), optional under `dirs`.
- `ensure` behaviour identical to upwell-dirs; every `unsafe` block has a `SAFETY:` note.

## Review Focus

- Empty, `.`/`..` or separator-containing application names are rejected, never resolved to a
  shared parent directory.
- `ensure` on an existing unsafe directory fails without changing its mode.
- A layout without state/runtime falls back to data/cache; tmp is never chmod-ed.
- `EnsuredDir` drop releases the Windows protection (Windows CI).
- `Directories::resolver()` answers every label `entries()` lists.

---

### Task 1: Layouts and `Directories`

**Files:** Create `src/dirs/{mod.rs,kind.rs,layout.rs,directories.rs,error.rs,tests.rs}`;
modify `Cargo.toml`, `src/lib.rs`.

**Interfaces — Produces:** `DirKind`, `Layout`, `AppLayout`, `Native`, `Xdg`, `Rooted`,
`Directories<L>::{new, for_app, from_project, from_path, layout, path, config_dir, entries,
resolver}`, `DirectoriesError`.

- [ ] Tests: rooted paths per kind; `entries()` order/labels; `resolver()` resolves `${@runtime}`;
  custom layout fallbacks (state→data, runtime→cache, tmp→temp dir); invalid application names
  rejected; Xdg/Native app dir name is the unixy name (non-Apple, non-Windows).
- [ ] Implement; `cargo nextest run --all-features dirs::` → PASS.
- [ ] Commit `feat(dirs): add Directories with static Native, Xdg and Rooted layouts`.

### Task 2: `ensure` and Windows CI

**Files:** Create `src/dirs/private/{mod.rs,unix.rs,windows.rs,other.rs,tests.rs}`; modify
`src/dirs/directories.rs`, `.github/workflows/ci.yaml`.

**Interfaces — Produces:** `Directories::ensure(DirKind) -> io::Result<EnsuredDir>`, `EnsuredDir`.

- [ ] Port the upwell-dirs unix and windows tests; add tmp-is-not-private.
- [ ] Port `ensure_private_directory` (unix, windows, other); `cargo nextest run --all-features dirs::` → PASS.
- [ ] Run Clippy and Tests on ubuntu, macos and windows; commit `feat(dirs): create private directories with ensure`.
