# Files, FilePattern and a private profile plan (sources PR 3 of 8) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The legacy loaders run a private profile plan built from the loading primitives
`Files` and `FilePattern`, which replaces the bespoke search in `Discovery`. The files read,
their order and the public API stay as they are.

**Architecture:** `crate::sources` gains `pattern` (`FilePattern`, `PatternError`,
`InvalidName`), `files` (`Files`: a directory search by base name, one named file beside a
base, or one exact file, with the exact-root narrowing) and `profile` (`ProfilePlan`, `Select`,
`Selector`). `managed::discovery` keeps only the `Discovery` enum (`Nothing`, `Memory`,
`Profiles(ProfilePlan)`), its run helper and the legacy error mapping. The loaders build
`ProfilePlan::new(root, "{base}-{name}")` with `Select::given` or `Select::all`.

**Tech Stack:** Rust 2024, MSRV 1.91; `thiserror` (existing); no new dependency.

> **Reworked onto the static format set (owner review of the stack, 2026-12-01).**
> `Files::request::<S>(requests)` searches `S::extensions()` and builds each file with
> `File::<S>::by_extension`. `Files` and `ProfilePlan` implement `Plan<S>` for every set `S`, so
> the run's set flows in as a type. The task text below still passes `&Formats`; read it with
> this substitution.

**Spec:** `docs/superpowers/specs/2026-11-30-sources-and-plans-design.md` (sections Loading
primitives: `Files` and `FilePattern`, ProfilePlan (Rounds, Selection rules, Names), Edge
cases, The baseline, Implementation PRs item 3).

## Global Constraints

- Everything new is crate-private. The public API is unchanged and the baseline passes
  unedited.
- Only items with a non-test caller; no `dead_code` allowances. Trait impls (`impl Plan for
  Files`) are not dead code.
- `FilePattern`: `{name}` exactly once, `{base}` any number of times, `{{`/`}}` literal braces,
  any other placeholder an error. `/` separates directories. An absolute template, a `.` or `..`
  segment, an empty segment and a trailing `.` are `PatternError`s. Extensions come from the
  formats, never the pattern.
- Names match `[A-Za-z0-9_-][A-Za-z0-9_.-]*`, checked by `FilePattern::stem`. An `InvalidName`
  reports the character position, never the name.
- `Files::new(dir, base)`: every `<dir>/<base>.<ext>` per format extension, in search order,
  each optional. `Files::exact(path)`: required, format by extension; an unknown or missing
  extension (or a non-UTF-8 stem) is `UnsupportedFormat { path }`. An exact root narrows a
  profile to `<parent>/<stem-of-pattern>.<root ext>`, optional, parsed by the root's format.
- `Selector::Given` is verbatim; `Selector::Env` is split on `,`, trimmed, empties dropped; a
  resolver failure is `Provider { key }`. `Select::all` lists selectors highest priority first
  and concatenates lower-priority names first.
- The selection runs at `Phase::Load` only; a reload keeps it.
- Tests in `<module>/tests.rs`; files near 400 lines split.

## Rulings

- **An invalid profile name is skipped with a `warn` log naming its position.** The spec makes
  it `InvalidSelection`, a variant that arrives with the selection errors after PR 5; until then
  no public variant can carry it. Today such a name builds a path that almost never exists and is
  skipped as an absent optional file, so skipping keeps the observable behaviour closest to
  today. CHANGELOG: Changed.
- **Live subset.** `Files::formats`, `Files::format` and the `formats`/`format` fields wait for
  their first caller (PR 5), as do `Select::first` and `Selector::BaseKey`.
- **`Files::base` on an exact file with a non-UTF-8 stem returns an empty base.** Such a root
  fails its own request with `UnsupportedFormat` in round 0, before any profile is resolved.

## Review Focus

- `load_file` with profiles reads only `<stem>-<profile>.<ext>` with the root's extension, even
  when another format's sibling exists. Test in Task 2 (`exact_root_narrows_profiles`).
- A pattern stem with `/` (`"{base}/{name}"`) resolves under the directory, never outside it.
  Test in Task 1.
- `UPWELL_PROFILES` names come before explicit ones (`load_in`), and a repeated profile merges
  again at its later position. Test in Task 2 and baseline precedence rows.
- An invalid profile name among valid ones skips only that name. Test in Task 2.
- The selection is frozen across a reload. Existing `discovery` tests.

---

### Task 1: `FilePattern` and `Files`

**Files:**
- Create: `src/sources/pattern.rs`, `src/sources/pattern/tests.rs`, `src/sources/files.rs`,
  `src/sources/files/tests.rs`
- Modify: `src/sources/mod.rs`, `src/managed/discovery.rs` (the directory and exact searches
  request through `Files`; the base pattern through `FilePattern`)

**Interfaces:**
- Produces:
  - `FilePattern::new(template: &str) -> Result<FilePattern, PatternError>`;
    `FilePattern::stem(&self, base: &str, name: &str) -> Result<PathBuf, InvalidName>`.
  - `PatternError` (`thiserror`, `Clone, Copy, Debug, PartialEq, Eq`): `MissingName`,
    `RepeatedName`, `UnknownPlaceholder { position }`, `UnmatchedBrace { position }`,
    `Absolute`, `DotSegment`, `EmptySegment`, `TrailingDot`.
  - `InvalidName { position: usize }` (`thiserror`, `Clone, Copy, Debug, PartialEq, Eq`).
  - `Files::new(dir: impl Into<PathBuf>, base: impl Into<Cow<'static, str>>) -> Files`;
    `Files::named(dir, base, pattern: &FilePattern, name: &str) -> Result<Files, InvalidName>`;
    `Files::exact(path: impl Into<PathBuf>) -> Files`; `Files::base(&self) -> (&Path, &str)`;
    `Files::profile(&self, pattern: &FilePattern, name: &str) -> Result<Files, InvalidName>`
    (named beside the base, narrowed for an exact root);
    `Files::request(&self, formats: &Formats, requests: &mut Requests) -> Result<(),
    ConfigError>`; `impl Plan for Files` (one round).

- [x] **Step 1: Write the failing pattern tests:** `stem_substitutes_base_and_name` (`{base}-{name}`
  → `application-dev`, `{base}.{name}` → `dev.redis`, `{base}/{name}` → `dev/redis`,
  `{{{name}}}` → `{dev}`, `{base}{base}-{name}`); `rejected_templates` (table: `""` and
  `"{base}"` MissingName, `"{name}{name}"` RepeatedName, `"{ext}.{name}"` UnknownPlaceholder
  `{ position: 0 }`, `"{name"` and `"}{name}"` UnmatchedBrace, `"/{name}"` Absolute,
  `"../{name}"` and `"./{name}"` DotSegment, `"a//{name}"` and `"{name}/"` EmptySegment,
  `"{name}."` TrailingDot); `names_follow_the_file_name_rules` (valid: `dev`, `eu-west_1`,
  `a.b`, `-x`, `_`; invalid with position: `""` 0, `.hidden` 0, `a/b` 1, `a b` 1, `dév` 1,
  `a\b` 1).
- [x] **Step 2: Write the failing `Files` tests:** `new_requests_each_extension_in_search_order`,
  `named_resolves_the_pattern_beside_the_base` (including a `/` stem under the directory),
  `exact_is_required_and_picks_its_format`, `exact_without_a_claiming_format_is_unsupported`,
  `base_is_dir_and_base_or_parent_and_stem`, `exact_root_narrows_profiles` (only
  `app-dev.lines` is requested although `app-dev.other` exists), `files_is_a_one_round_plan`.
- [x] **Step 3: Run** `cargo nextest run --all-features -E 'test(/sources::/)'`. Expected: fails
  to compile.
- [x] **Step 4: Implement** `pattern.rs` and `files.rs`, and make them live: `Discovery`'s
  directory search requests `Files::new(dir, "application")` and `Files::named(...)` with
  `FilePattern::new("{base}-{name}")`; the exact search requests `Files::exact` and
  `Files::profile`.
- [x] **Step 5: Run** the sources tests, then `just test`. Expected: PASS, baseline green.
- [x] **Step 6:** `just fmt`, `just check`, commit `refactor(sources): Files and FilePattern (#3,
  #4)`.

### Task 2: The private profile plan replaces `Discovery`'s search

**Files:**
- Create: `src/sources/profile.rs`, `src/sources/profile/tests.rs`
- Modify: `src/sources/mod.rs`, `src/managed/discovery.rs` (`Discovery::Profiles(ProfilePlan)`;
  `Profiles`, `Search` and `Selection` go), `src/managed/source.rs` (the loaders), `CHANGELOG.md`

**Interfaces:**
- Consumes: Task 1's `Files`, `FilePattern`, `InvalidName`.
- Produces:
  - `Selector { Given(Vec<String>), Env(Cow<'static, str>) }` (`Clone, Debug`).
  - `Select::all(selectors: impl IntoIterator<Item = Selector>) -> Select`,
    `Select::given(names: impl IntoIterator<Item = impl Into<String>>) -> Select`.
  - `ProfilePlan::new(root: Files, pattern: FilePattern) -> ProfilePlan`,
    `ProfilePlan::profiles(self, select: Select) -> ProfilePlan`,
    `ProfilePlan::selected(&self) -> &[String]`; `impl Plan for ProfilePlan`: round 0 selects at
    `Load` and requests the root (`Done` when no profiles), round 1 requests each profile via
    `Files::profile`, skipping an `InvalidName` with a `warn`.

- [x] **Step 1: Write the failing tests:** `given_is_verbatim_and_env_is_trimmed`,
  `all_puts_lower_priority_names_first` (`all([Given(["cli"]), Env("P")])` with `P = " a, ,b "`
  → `a, b, cli`), `an_env_failure_is_a_provider_error`, `a_root_alone_is_one_round`,
  `profiles_layer_in_selection_order_and_repeat` (`dev, eu, dev` → three profile layers),
  `an_invalid_profile_name_is_skipped` (`["../x", "dev"]` reads only `application-dev`),
  `a_reload_keeps_the_selection` (stored plan, `Phase::Reload`, resolver not consulted).
- [x] **Step 2: Run** them. Expected: fails to compile.
- [x] **Step 3: Implement** `profile.rs`; switch the loaders (`load_in_with_resolvers`:
  `Select::all([Given(profiles), Env("UPWELL_PROFILES")])`; `load_in_explicit` and `load_file`:
  `Select::given(profiles)`) and shrink `discovery.rs`. Add the CHANGELOG `Changed` line for
  skipped invalid profile names.
- [x] **Step 4: Run** the sources and discovery tests, then `just test`. Expected: PASS,
  baseline green.
- [x] **Step 5:** `just fmt`, `just check`, commit `refactor(sources): a private profile plan
  (#3, #4)`.
