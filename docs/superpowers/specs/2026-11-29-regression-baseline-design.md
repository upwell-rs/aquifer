# Regression baseline (aquifer#13) — design

Approved 2026-11-29.

## Intent

Pin today's loading and reload behaviour so the redesign (#1, #3, #4, #14) cannot change it
silently. A change in behaviour must show up as an edited table row in the same PR.

## Approaches

- **Behaviour tables behind one harness (picked).** Cases are data: files on disk, profiles,
  expected merged tree or error kind. One harness module is the only code that touches the
  current API, so #3 rewrites the harness and keeps the tables.
- Tests written directly against `ConfigManager`/`ConfigReloader`. Rejected: they are rewritten
  wholesale by #3 and stop being a baseline exactly when one is needed.

## Decisions

- An integration test target `tests/baseline/` (black box, public API only):
  `harness.rs`, `precedence.rs`, `sources.rs`, `reload.rs`.
- Trees compare as a format-agnostic `Tree` (`#[serde(untagged)]`: bool, integer, string, list,
  table), read with `get::<Tree>("")`. Errors compare as a test-owned `Failure` kind
  (`Io`, `Parse`, `UnsupportedFormat`), so #10's error redesign only edits the mapping.
- Profiles from `UPWELL_PROFILES` come from an in-memory `MapResolver`; no process environment.
- **Quirks are pinned as they are** (owner's call) and each gets a follow-up issue:
  reload ignores a profile file created after load; reload fails with an IO error while a file
  that existed at load is missing. Both are now fixed (#17, #18), and their rows assert what a
  fresh load reads.
- The "borrowing paths really borrow" item of #13 is deferred to #5/#8: today's deserializer
  is `DeserializeOwned` only, so nothing borrows yet.

## Non-goals

Changing any behaviour; the pre-existing unit tests (already ported with the history).
