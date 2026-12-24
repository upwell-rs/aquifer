When you need to commit anything use `mise exec -- git <command>` in order to load the correct git profiles via mise.

## What aquifer is

A standalone, layered configuration crate, extracted from `upwell-config` with its history
(upwell-rs/upwell). Upwell will depend on aquifer through a thin adapter (aquifer#14); aquifer
must stay usable by projects that have never heard of upwell. The design roadmap is the
GitHub issues aquifer#1–#15.

## Crate boundaries

- **The main crate lives at the repository root.** Companion crates live in `crates/<name>`
  (`aquifer-macros`, ...) and are created
  only when an issue needs one (aquifer#11). Add `"crates/*"` to `workspace.members` with the
  first one.
- **No dependency on the upwell framework's crates, ever.** The standalone `upwell-utils`
  crates (`upwell-secret`, `upwell-live`, `upwell-format`) are allowed: they know nothing of
  upwell. Aquifer never names the upwell framework; upwell integrates aquifer through its own
  adapter (aquifer#14). Generic building blocks upwell needs, such as the `Reloader`, belong
  here, while DI, hooks and discovery stay in upwell.
- **Heavy dependencies go to companion crates**, light concepts are additive features.
  Formats and profiles are features of `aquifer`, not companion crates: `format::toml` behind
  `toml`, `format::yaml` behind `yaml`, profiles behind `profiles` (aquifer#2, #4), and writing
  settings back behind `write` (aquifer#65).
- **Features only add API.** Enabling a feature never changes an existing signature or
  behaviour. There are three documented exceptions, all owner decisions. The first is
  `serde-blanket` (aquifer#5): it makes every `Deserialize` type a `Codec` and compiles out the
  built-in impls of the types serde reads, which then read through serde with the same results,
  so it takes impls away for every crate in the build. It is off by default, the gates run every
  other feature together, and it has gates of its own (`just blanket`). The second is `json5`
  (upwell#523): with it on, `Enabled` reads `.json` files with `Json5`, which accepts everything
  JSON does and more, and still writes them as strict JSON when `json` or `sonic-rs` is on. The
  third is `float_roundtrip` (upwell#523): with it on, `Json` decodes every float to the nearest
  `f64`, so a float it read slightly off without the feature now reads exactly, and it turns on
  `serde_json`'s feature of the same name for the whole build. No other feature may change what
  exists.
- The core stays synchronous and runtime-agnostic: runtime integrations such as tokio are
  optional, feature-gated modules (`aquifer::tokio`, aquifer#7). Without their feature the crate
  depends on no runtime.

## Claude Code plugins

`.claude/settings.json` registers the `rustsmith` marketplace (`retrokiller543/rustsmith` on
GitHub) and enables `rust-core`, `rust-project`, `rust-serialization` and `rust-macros` from it.
Claude Code offers to add the marketplace and install them when you trust the folder; to do it by
hand, run `/plugin marketplace add retrokiller543/rustsmith`, then `/plugin install
<name>@rustsmith` for each. They are recommended for agents working here, not required to build.

## GitHub delivery workflow

- **PR ownership.** The project owner reviews, approves, and merges pull requests. Agents must never
  merge a pull request, even when CI and automated review are green.
- **Completion gate.** Do not consider a feature or issue complete until automated review explicitly
  reports that no issues remain.
- **Review conversations.** After addressing a review finding, resolve its GitHub review conversation.
- **Early tracking PRs.** When starting an epic, immediately create its branch and tracking pull
  request so progress and automated review are visible as work is added.
- **Branch names.** Prefer `<branch-type>/<epic-or-module>/<issue-or-feature>/<optional-additional-path>`.
  Examples: `feat/sources/3/plans` and `fix/reload/6/catch-unwind`.
- **Squash merges.** Pull requests, release branches included, are squash-merged (or rebased),
  never merged with a merge commit.
- The default branch is `master`, and holds only stable versions. **While a release branch is
  open, pull requests target it, not `master`**: currently `release/stable-api`.

## Releases

Releases run through [release-flow](https://github.com/retrokiller543/release-flow)
(`.github/workflows/release.yaml`, `release-plz.toml`); the README there describes the flow.

- **Generated changelog.** release-plz writes `CHANGELOG.md` from the conventional squash-commit
  titles when a release PR is opened, so pull requests never edit it: give each one a clear
  `type(scope)!: summary (#issue)` title instead. A stable release folds the sections of its
  pre-releases into its own (release-flow).
- **Versions.** The workspace stays at `0.0.0` until the first release, which runs *Release* on
  the release branch with `version: 0.1.0` and `pre: pre`. `pre` is empty by default, for a
  stable release, so type it for a pre-release. Never edit the version by hand: the release PR
  sets it, and merging it publishes.
- **Pre-releases** (`X.Y.Z-pre.N`, `X.Y.Z-rc.N`) publish from the release branch. For the
  stable `X.Y.Z`, squash-merge the release branch into `master` at its last pre-release:
  release-flow's `publish` then writes the changelog since that pre-release, sets the stable
  version, folds the pre-releases' sections in, commits `chore: release vX.Y.Z` to `master` and
  publishes it. Running *Release* on the release branch with an empty `pre` first, to set the
  stable version there, works too.
- **Only releases start a Release run.** Changing `Cargo.toml` on a feature branch, or merging it
  into a release branch (a new dependency, say), runs no Release job. Keep the release PR's
  `chore: release <version>` title: on a release branch, that title in the squash commit is what
  starts the publish job.

## Before every commit / PR

- **Format.** Run `just fmt` before committing. `cargo fmt --all -- --check` must pass; CI
  enforces it, so never push without it.
- **Lint.** `cargo lint` (alias for `cargo clippy --workspace --all-targets --features <every
  feature but serde-blanket> --locked -- -D warnings`; CI runs the alias itself) must be clean.
  Reproduce failures with it, not a per-crate clippy. The feature list is repeated in the
  alias, the justfile (`gate_features`), CI (`GATE_FEATURES`) and
  `[package.metadata.docs.rs]`: a new feature goes into all four.
- **Everything.** `just check` runs every gate CI runs: fmt, lint, tests, the feature matrix
  (`just features`: no features, then each non-format feature alone; the format features run
  only with none and with all), the `serde-blanket` build (`just blanket`: lint, tests and
  doctests with every feature, then lint and tests with the blanket alone), doctests,
  `cargo deny check`, the packaging of every published crate (`just package`) and the
  MSRV build (`just msrv`, which installs the `rust-version` toolchain
  if it is missing).

## Standard tests

- `just test` runs nextest with every feature but `serde-blanket`, then with the default
  features only; `just blanket` runs the tests with the blanket.
- Run doctests with `just test-doc`; nextest does not execute them.
- Do not enable retries in repository test commands. Intermittent failures must remain visible.

## Test layout

Test modules always live in their own file, never inline in an impl file. For a module `foo`
(`foo.rs` or `foo/mod.rs`), declare `#[cfg(test)] mod tests;` in the module and put the tests in a
sibling `foo/tests.rs` (a `foo.rs` file may keep its `foo/tests.rs` submodule without becoming
`foo/mod.rs`). This keeps impl files clean and avoids the `clippy::items_after_test_module` lint.

## Code organization

- Apply the boy-scout rule when touching code: improve nearby structure rather than adding to an
  already difficult file or function.
- Treat files around 400 lines as a strong decomposition signal, not a hard limit. Split large files
  into cohesive directory modules when practical.
- Keep functions small enough to understand independently. Extract reusable logical steps instead of
  extending long orchestration functions.
- Put substantial feature-gated concerns in dedicated cfg-gated modules rather than scattering many
  item-level `cfg` attributes through a large shared module.
- When an issue is discovered outside the immediate change, fix it if the change is low-risk and can
  be verified without regressions. Otherwise record a concrete, discoverable follow-up (an issue)
  rather than silently ignoring it.
