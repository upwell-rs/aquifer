# Aquifer on upwell-utils: secret, live and a full format replacement

**Branch:** feat/reload/523/upwell-utils
**Issue:** upwell-rs/upwell#523

## Goal

Aquifer stops carrying its own copies of what `upwell-rs/upwell-utils` provides:

- `Secret<T>` comes from `upwell-secret` and `Live<T>` from `upwell-live`. This is already
  built (T1).
- Aquifer's hand-written format layer (`crates/aquifer-value/src/format`, `src/format`: about
  4,500 non-test lines) is replaced by `upwell-format`. That covers parsing, ids, sets, errors,
  render limits, and the editors that keep comments and layout.

The owner wants `upwell-format` to be the one place for all their format needs, editing
included. So `upwell-format` is extended first, with everything aquifer does and everything
fast-http needs:

- the config formats JSON5, RON and sonic-json;
- the HTTP formats form, CBOR, MessagePack and XML;
- encoding with a per-call context (`EncodeWith`);
- Accept negotiation, and lookups that read leniently and write strictly;
- an `edit` feature.

## Acceptance criteria

- `upwell-format` 0.2.0 is on crates.io with:
  - `FormatId: Ord`;
  - `Location::new -> Option` and `Location::of_offset`;
  - `FormatError` with `reason`, `path`, `without_source()` and `with_boxed_source()`;
  - `Format::LIMITS`;
  - `Format::LENIENT`, and `FormatSet` with per-index `extensions`, `media_types`, `limits`
    and `lenient`, plus `find_reader`, `find_writer` and `negotiate`. Names stay ungated;
  - `EncodeWith<T, C>` and `EncodeWithSet<T, C>`;
  - a fixed-reason table on TOML syntax errors;
  - the formats `Json5`, `Ron`, `SonicJson`, `Form`, `Cbor`, `MessagePack` and `Xml`, plus `Pretty<F>`;
  - an `edit` feature with `Edit`, `Document`, `Edits`, `EditSet`, `Rewrite<F>` and the four
    editors that keep comments and layout (TOML, the JSON family, YAML and RON);
  - upwell-utils#5's leftovers fixed.
- Aquifer depends on `upwell-secret`, `upwell-live` and `upwell-format`. It has no `Format`,
  `FormatId`, `FormatSet`, `Nil`, `Cons`, `Location`, `SyntaxError`, `Edit`, `Document`,
  `EditSet`, `Edits`, `Rewrite`, format limits table or editor of its own. Each is
  `upwell-format`'s, re-exported at today's paths (`aquifer::Toml` is `upwell_format::Toml`).
- Any type that implements `upwell_format::Format` and serde `Decode<T>` loads as an aquifer
  config format, with no aquifer trait to implement. A test shows it with a custom format.
- Aquifer's security rule holds: no error aquifer returns keeps a parser's or writer's error.
  Tests assert that `source()` is `None` on syntax errors from parsing, editing and rendering
  for every format.
- Behaviour is unchanged except as listed under Approach → "Accepted changes". Every existing
  aquifer test passes, with only the changes listed there. The editor tests move to
  `upwell-format` with the editors.
- `just check` passes on every branch in both repositories. Each PR states its code-line count.

## Approach

### Two repositories, two stacks

`upwell-format` changes first, in a GitHub stack in `upwell-rs/upwell-utils` on `master`
(T2 → T6). The owner merges it and runs *Release* for `upwell-format` with `version: 0.2.0`.
This is a breaking release: `FormatId::as_str` takes `self`.

Aquifer's stack is on `release/stable-api` (T1 → T7 → T8). T7 starts only once 0.2.0 is
published, so no aquifer commit names a path or git dependency.

The `/work` mod registers branches in this checkout only, so the upwell-utils branches are
under **No branch**. The lead makes their worktrees by hand in `../upwell-utils-worktrees/` and
briefs those implementers with the path.

| Repository | Base | Branch | Task |
|---|---|---|---|
| upwell-utils | `master` | `feat/format/523/core` | T2 |
| upwell-utils | `feat/format/523/core` | `feat/format/523/config-formats` | T3 |
| upwell-utils | `feat/format/523/config-formats` | `feat/format/523/http-formats` | T4 |
| upwell-utils | `feat/format/523/http-formats` | `feat/format/523/edit` | T5 |
| upwell-utils | `feat/format/523/edit` | `feat/format/523/ron-editor` | T6 |

### upwell-format: core (T2)

**`FormatId`** derives `PartialOrd, Ord`, and its accessor becomes
`pub const fn as_str(self) -> &'static str`.

**`Location`** derives `PartialOrd, Ord`, and gains two functions:
- `pub const fn new(line: usize, column: usize) -> Option<Self>`, which is `None` when either
  is 0;
- `pub fn of_offset(input: &[u8], offset: usize) -> Self`, the private `location_at` made
  public.

**`FormatError`** gains:
- `reason: Option<&'static str>`, with `with_reason(self, &'static str) -> Self` and
  `reason()`;
- `path: Option<String>`, the dotted key path where an edit or encode failed (key names only,
  never values), with `with_path(self, impl Into<String>) -> Self` and `path()`;
- `without_source(self) -> Self`, the form a caller keeps when the input may hold secrets;
- `with_boxed_source(self, Box<dyn Error + Send + Sync>) -> Self`, for fast-http's `BoxError`.

`Display` appends ` at '{path}'` and `: {reason}` when they are set. Built-in formats keep the
parser's error as `source`, and aquifer calls `without_source()` on every error it keeps.

**`Format::LIMITS`** says what a format's writer can hold. It is an associated const with a
default, so existing formats are unaffected:

```rust
const LIMITS: Limits = Limits::ANY;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Limits {
    pub null: bool,
    pub ints: IntRange,
    pub non_finite: bool,
    pub integral_floats: bool,
    pub root_map: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum IntRange { I64, I64OrU64, I128 }
```

`Limits::ANY` allows everything (`ints: I128`). The values for TOML, YAML and JSON come from
aquifer's `src/format/{toml,yaml,json}.rs`; the other formats get theirs in T3 and T4. Aquifer
keeps only the tree walk that checks a `ConfigValue` against them.

**Names stay ungated** (owner: a feature gates a dependency, not a concept).
- `ID` is required. `EXTENSIONS` and `MEDIA_TYPES` keep defaulting to `&[]`, so a format declares
  only the names that apply to it.
- `Key::{Id, Extension, MediaType}`, the media-type helpers and `negotiate` are always available.
- An unused const or function never reaches a binary, so aquifer pays nothing for media types
  and fast-http pays nothing for extensions.
- A consumer that names a format differently, such as `.conf` read as TOML, wraps it in its own
  unit type that delegates, the pattern `Pretty<F>` uses. The README shows it.

**Read leniently, write strictly** (owner). `Format` gains `const LENIENT: bool = false;`. It
means the format reads a superset of what the other formats sharing its names read, as `Json5`
does over JSON. Lookups know which way they go, so a set's order does not decide it:
- `find_reader(key)`: the first lenient format claiming `key`, or else the first claiming it.
  Any input the strict formats accept still reads.
- `find_writer(key)`: the first format claiming `key` that is not lenient, or else the first
  claiming it. Output is always the strictest form available.
- Today's `find` is removed; 0.2.0 is breaking anyway.

**`FormatSet`** gains:
- `fn extensions(index: usize) -> &'static [&'static str]`;
- `fn media_types(index: usize) -> &'static [&'static str]`;
- `fn limits(index: usize) -> Option<Limits>`;
- `fn lenient(index: usize) -> bool`;
- `find_reader` and `find_writer`, provided over the per-index functions;
- a provided `fn negotiate(accept: Option<&str>) -> Option<usize>`, which picks a format to
  *write*. It is ported from fast-http's `crates/core/src/media/mod.rs` `negotiate`:
  - `q` is counted in thousandths;
  - `*/*` and `type/*` rank by specificity;
  - `q=0` excludes a type;
  - among equally ranked formats, a strict one beats a lenient one, and then the earlier one wins;
  - a missing header gives the first strict format;
  - an empty set gives `None`.
- the public free function `negotiate(accept, len, media_types)` that fast-http can call
  directly.

**`EncodeWith`** encodes with a per-call context, such as fast-http's `&Parts`:

```rust
pub trait EncodeWith<T: ?Sized, C: ?Sized>: Format {
    fn encode_with(value: &T, context: &C) -> Result<Vec<u8>, FormatError>;
}
impl<T: ?Sized, C: ?Sized, F: Encode<T>> EncodeWith<T, C> for F { /* ignores the context */ }

pub trait EncodeWithSet<T: ?Sized, C: ?Sized>: FormatSet {
    fn encode_with(index: usize, value: &T, context: &C) -> Result<Vec<u8>, FormatError>;
}
```

`EncodeWithSet` is implemented for `Nil`, `Cons`, a single format and tuples, like
`EncodeSet`. The blanket impl means a format that implements `Encode<T>` cannot also give
`EncodeWith<T, C>` its own behaviour. A format that reads the context implements `EncodeWith`
only. The crate docs say so, and a test shows such a format.

**`Toml`'s syntax errors** get a fixed reason from a table ported from aquifer's
`crates/aquifer-value/src/format/toml/reason.rs`.

**upwell-utils#5:**
- one out-of-range index error for single, tuple and `Cons` sets;
- one `data_at` helper;
- one cfg alias in place of the repeated `cfg(any(...))`.

### upwell-format: formats (T3, T4)

Each format is behind its own feature:

| Type | `ID` | Extensions | Media types | Feature | Crate | Task |
|---|---|---|---|---|---|---|
| `Json5` | `json5` | `json5`, `json` | `application/json5`, `application/json` | `json5` | json5 1.3 | T3 |
| `Ron` | `ron` | `ron` | none | `ron` | ron 0.12 | T3 |
| `SonicJson` | `sonic-json` | `json` | `application/json` | `sonic-rs` | sonic-rs 0.5 | T3 |
| `Form` | `form` | none | `application/x-www-form-urlencoded` | `form` | serde_urlencoded 0.7 | T4 |
| `Cbor` | `cbor` | `cbor` | `application/cbor` | `cbor` | ciborium 0.2 | T4 |
| `MessagePack` | `msgpack` | `msgpack` | `application/msgpack`, `application/vnd.msgpack`, `application/x-msgpack` | `msgpack` | rmp-serde 1.3 (`to_vec_named`) | T4 |
| `Xml` | `xml` | `xml` | `application/xml`, `text/xml` | `xml` | quick-xml 0.42 (`serialize`) | T4 |

**`Pretty<F>`** (T3) is a format with `F`'s identity. Its `Decode<T>` delegates to `F`. Its
`Encode<T>` writes the pretty form for `Json`, `SonicJson`, `Ron` and `Toml`, and `Yaml`'s
normal output, which is already block style.

**Other T4 changes:**
- a `full` feature with every format;
- `upwell-format`'s `rust-version` becomes 1.86, quick-xml's floor; the other crates stay at
  1.85.

**JSON5 reads, the JSON formats write** (owner). JSON5 reads everything JSON does, so `Json5` is
`LENIENT` and claims `json` and `application/json` as well as its own names.
- **Reading:** with the `json5` feature on, a `.json` file or an `application/json` request
  body reads through `Json5`, so comments, trailing commas and unquoted keys are accepted.
- **Writing:** a `.json` file or an `Accept: application/json` response is written by
  `SonicJson` or `Json`. JSON5-only syntax such as `Infinity` is never written where JSON is
  expected. A `.json5` file has only `Json5` as a claimant and is written by it.
- `Json5`'s docs and the README say it reads everything JSON does.
- A test parses the same JSON document through `Json` and `Json5` into equal values.

**`Enabled`** order: `SonicJson, Json, Json5, Toml, Yaml, Ron, Postcard, Form, Cbor, MessagePack, Xml`.
- The order no longer decides between reading and writing; `LENIENT` does.
- `SonicJson` comes before `Json`, so turning on `sonic-rs` takes over plain JSON in both
  directions, as it does in aquifer today.

**CI feature matrix:** none, each feature alone, and all. 2^12 combinations is not practical,
so this replaces the 16-combination matrix agreed for 0.1.

**YAML** stays on serde_yaml_ng 0.10. The owner asked for the most stable option:
- It uses the same libyaml engine as serde_yaml, and its API has been unchanged since May 2024.
- Aquifer and `upwell-format` already use it, and `cargo deny` is clean.
- serde-saphyr has had three major versions since August 2026, with MSRV 1.89.
- fast-http moves off serde_norway when it adopts `upwell-format`.

**Stays in fast-http:** its HTTP status mapping, body limit, SSE/NDJSON and problem details.

### upwell-format: editing (T5, T6)

The `edit` feature mirrors aquifer's `write`: it enables `toml_edit` 0.25, `jsonc-parser`
0.34 and `yaml-edit` 0.3. Each editor is compiled when both `edit` and its format's feature are
on. Module `upwell_format::edit`:

```rust
/// A self-describing value an edit writes: what any `Serialize` value becomes.
#[derive(Clone, Debug, PartialEq)]
pub enum Value { Null, Bool(bool), Int(i128), Float(f64), Str(String), Seq(Vec<Value>), Map(Vec<(String, Value)>) }
pub fn to_value<T: Serialize + ?Sized>(value: &T) -> Result<Value, FormatError>; // a serde Serializer
// Value: Serialize + Deserialize (deserialize_any; a repeated key keeps its first position and last value)

pub trait Edit: Format {
    type Document: Document;
    fn open(text: &str) -> Result<Self::Document, FormatError>;
}
pub trait Document {
    fn set(&mut self, path: &[&str], value: &Value) -> Result<(), FormatError>;
    fn remove(&mut self, path: &[&str]) -> Result<bool, FormatError>;
    fn finish(self) -> Result<String, FormatError>;
}
/// A recorded list of edits; `Debug` prints paths only, never values.
pub struct Edits { /* Set { path, value: Value } | Remove { path } */ }
impl Edits {
    pub fn new() -> Self;
    pub fn set<T: Serialize + ?Sized>(&mut self, path: &[&str], value: &T) -> Result<&mut Self, FormatError>;
    pub fn remove(&mut self, path: &[&str]) -> &mut Self;
    pub fn apply<F: Edit>(&self, text: &str) -> Result<String, FormatError>;
}
pub trait EditSet: FormatSet {
    fn edit(index: usize, text: &str, edits: &Edits) -> Result<String, FormatError>;
}
/// The editor of a format with no layout-keeping one: decode, change, encode `Pretty<F>`.
pub struct Rewrite<F>(/* Value, PhantomData<F> */);
impl<F> Document for Rewrite<F> where F: Decode<Value>, Pretty<F>: Encode<Value>;
```

**Editors:**
- `TomlDocument` (toml_edit);
- `JsonDocument` for `Json`, `SonicJson` and `Json5` (jsonc-parser). Every dialect *opens* the
  text with jsonc-parser's lenient options (comments, trailing commas, loose property names,
  single quotes). The strict JSON editor can therefore edit a `.json` file that holds JSON5
  syntax and keep that syntax, while what it *writes* obeys its own format's `LIMITS`;
- `YamlDocument` (yaml-edit);
- `RonDocument` (hand-written, T6).

All four move from aquifer with their tests, taking `&Value` instead of `&ConfigValue`.
Aquifer passes a `ConfigValue` through its `Node` (`Serialize`), which writes each string as
its source text, so `${…}` placeholders stay as written.

**Errors:**
- Every editor error is a `FormatError` with the path, a fixed reason and no source.
- What aquifer calls `Shape` and `NotATable` today becomes kind `Data`, with reasons such as
  `"a parent of the key is not a table"`.
- What a format cannot hold is checked against `F::LIMITS` with a path before writing.

`#[diagnostic::on_unimplemented]` on `Edit` and `EditSet` moves with them.

### How aquifer uses it

**Parsing (T7).** Every format parses through `upwell-format`: `F::decode::<Raw>(text.as_bytes())`,
then `Raw::into_value()`, which parses `${…}` in each string leaf and keys its errors by leaf
path.

`Raw` (`crates/aquifer-value/src/format/tree.rs`) becomes the one tree path for all formats. It
gains:
- TOML datetimes: the `$__toml_private_datetime` map becomes the datetime's string;
- YAML tags: `visit_enum` unwraps a tagged value to its content;
- non-string map keys become their text (`1`, `true`, `null`). A sequence or map key is a
  `ParseErrorKind::Message` naming the leaf path.

The aquifer-side bound is one trait with a blanket impl, so no format implements anything
aquifer-specific:

```rust
/// A set of formats aquifer can read config from: every `upwell_format::FormatSet` whose
/// formats decode the config tree.
pub trait ConfigFormats: upwell_format::FormatSet + upwell_format::DecodeSet<Raw> {}
impl<S: upwell_format::FormatSet + upwell_format::DecodeSet<Raw>> ConfigFormats for S {}
```

- `ConfigManager<S>`, `Reloader<S>`, `Plan<S>`, `File<S>`, `Files`'s `Narrowing` and the rest
  bound on `ConfigFormats` in place of today's `FormatSet`.
- Today's `FormatSet` methods become free functions in
  `crates/aquifer-value/src/format/set.rs`, over `upwell_format::FormatSet`, `Key` and
  `DecodeSet`:
  - `claims`, `parse_by_extension` (through `find_reader`), `parse_first`, `parse_by_id`;
  - `writer_by_extension` (through `find_writer`; today's `id_by_extension`), `first_id`;
  - `extensions`, deduplicated and in search order.
- `ParseErrorKind::Syntax(SyntaxError)` becomes `Syntax(FormatError)`, and
  `TemplateErrorKind::Syntax` follows. Every `FormatError` aquifer keeps goes through one
  conversion that calls `without_source()`.
- Aquifer keeps its own `Enabled` alias:
  - in the order Toml, Yaml, SonicJson, Json, Json5, Ron (as today; `Json5::LENIENT` decides
    reading against writing);
  - still collapsing to the single format when one feature is on, so
    `ConfigManager == ConfigManager<Toml>` stays true.

  It is a selection of upwell's types; Postcard and the HTTP formats are not config file
  formats.
- Aquifer's format features forward to `upwell-format`'s, for example
  `toml = [..., "upwell-format/toml"]`.
- `aquifer-macros`' `defaults!` keeps its `BUILTINS` table and names upwell's ids.

**Render and edit (T8).**
- `render::<F>(value: &ConfigValue)` stays in aquifer. It:
  1. checks the tree against `F::LIMITS` (`ConfigValue`-specific, with aquifer's pathful
     `RenderError`);
  2. encodes `Node(value)` through `Pretty<F>`;
  3. maps a writer error to `RenderError`, dropping it as today.
- `RenderSet` becomes `EncodeSet<Node>` dispatch through `Key::Extension`.
- Aquifer's `src/format/edit`, its editors and its limits table are deleted. The `write`
  feature forwards to `upwell-format/edit`.
- `StagedEdit`, `Reloader::edit_file` and the transaction build an `upwell_format::edit::Edits`
  from `Node`s and dispatch through `EditSet` by `FormatSet` index. The index is found with
  `Key::Id`, from `WriteTarget.format`, which records the *writer* (`writer_by_extension`).
- The transaction re-reads the edited text the way the file is loaded, through
  `parse_by_extension`'s reader, not through the writer's id. A `.json` file edited by `Json`
  that keeps JSON5 comments then still reads back.
- Editor errors arrive as `FormatError` (kind, path, reason, no source).

### Accepted changes

These are visible differences, all before 0.1.0:

- TOML tables keep document order, as every other format already does. Today they come out
  sorted via `toml::Value`.
- With the `json5` feature on, `.json` files are read by `Json5`, so JSON5 syntax is accepted in
  them. Writes to them still go through the strict JSON editor:
  - JSON5 syntax already in the file is kept;
  - new values are strict JSON, and `Infinity` or `NaN` is an error naming the path.

  Without `json5`, nothing changes.
- YAML complex keys (a sequence or map as a key) are an error naming the path. Today they are
  stringified with `Debug`.
- `WriteErrorKind::{Shape, NotATable, Render}` coming from editors become
  `WriteErrorKind::Edit(FormatError)`. The `Render` variant remains for `render::<F>`.
- Public API: the trait and error names above. A custom format implements
  `upwell_format::Format` plus serde `Decode`, and `upwell_format::edit::Edit` for writing.

## Rules check

- **CLAUDE.md "No `upwell-*` dependencies, ever"**: this conflicts as written. The rule's
  purpose is that aquifer never depends on the upwell framework and stays usable without it,
  and the upwell-utils crates are framework-free leaves. T1.2 amends the rule. Approving this
  plan approves that amendment.
- **CLAUDE.md "Features only add API"**: format features and `write` forward to
  `upwell-format`'s and only add types. `serde-blanket` is untouched.
- **CLAUDE.md "Heavy dependencies go to companion crates; formats are features"**: formats and
  `write` stay features of `aquifer`. The editor dependencies move to `upwell-format`'s `edit`.
- **CLAUDE.md feature list in four places**: no aquifer feature is added or removed.
- **CLAUDE.md test layout / upwell-utils "tests in separate files"**: each new file
  `formats/<name>.rs` or `edit/<name>.rs` has its tests in `<name>/tests.rs`.
- **upwell-utils "Ask before adding a dependency"**: the owner asked for every format and the
  editors. Approving the plan approves json5, ron, sonic-rs, serde_urlencoded, ciborium,
  rmp-serde, quick-xml, toml_edit, jsonc-parser and yaml-edit.
- **upwell-utils "Code moves here only when at least two projects need it"**: the owner
  overrides it for the formats and the editors (Q1, Q2: "one stop shop").
- **upwell-utils "Every crate has its own rust-version"**: `upwell-format` becomes 1.86.
- **Aquifer security (errors never hold config text)**:
  - one conversion with `without_source()` in aquifer;
  - editors in `upwell-format` never attach a source;
  - per-format tests in both repositories.
- **RUST-# public API / semver**:
  - `upwell-format` 0.2.0 is breaking; its PRs are titled `feat(format)!` where they break.
  - The aquifer changes are pre-0.1.0 breaking changes on `release/stable-api`, titled
    `refactor(format)!`.
- **pr-size** (estimates, in code lines):

  | Task | Size |
  |---|---|
  | T1 | +40 / -219 |
  | T2 | about 800 |
  | T3 | about 700 |
  | T4 | about 450 |
  | T5 | about 1,100 (500 of them moved) |
  | T6 | about 1,200, a move of the RON editor, reviewed as one |
  | T7 | about 900, mostly deletions |
  | T8 | about 400 added, about 2,700 deleted |

- **github-stacks**: one stack per repository, registered with `gh stack` when the PRs open.
- **Changelog generated**: no PR edits `CHANGELOG.md`.

## Stacks

- **Aquifer**: base `release/stable-api`
  1. `feat/reload/523/upwell-utils`: T1
  2. `refactor/format/523/parse`: T7
  3. `refactor/format/523/render-edit`: T8
- **No branch**: T2, T3, T4, T5, T6

## Files to touch

upwell-utils:
- `Cargo.toml`, `crates/format/Cargo.toml`, `.github/workflows/ci.yml`, `justfile`, `crates/format/README.md`
- `crates/format/src/{lib,id,error,set,key,enabled,format}.rs`, new `crates/format/src/{negotiate,limits,encode_with}.rs` with `tests.rs` beside each
- `crates/format/src/formats/mod.rs`, `formats/toml.rs` + new `formats/toml/reason.rs`
- new `crates/format/src/formats/{json5,ron,sonic,pretty,form,cbor,msgpack,xml}.rs`, each with `formats/<name>/tests.rs`
- new `crates/format/src/edit/` (`mod.rs`, `value.rs`, `edits.rs`, `set.rs`, `rewrite.rs`, `toml.rs`, `jsonc.rs`, `yaml.rs`, `ron/**`), moved from aquifer `src/format/edit/**` and `src/format/{toml,yaml,ron}/edit*`

aquifer:
- `CLAUDE.md`, `Cargo.toml`, `crates/aquifer-value/Cargo.toml`, `crates/aquifer-macros/Cargo.toml`
- `crates/aquifer-value/src/format/**` (most files deleted), `crates/aquifer-value/src/{error,lib}.rs`
- `src/format/**` (editors, limits table and per-format files deleted; `render` and `mod.rs` remain), `src/error.rs`, `src/lib.rs`, `src/sources/**`, `src/managed/**`, `src/reload/**`, `src/write/**`, `src/watch/**`, `src/tokio/**`
- `crates/aquifer-macros/src/defaults.rs`, `crates/aquifer-macros/src/defaults/format.rs`
- tests under `tests/` and the `tests.rs` beside each touched module

## Open questions

- ~~**Should the edit layer move into upwell-format?**~~ Answered: move it into `upwell-format` behind an `edit` feature (owner: "one stop shop ... including editing").
- ~~**Should per-call encode context stay out of upwell-format?**~~ Answered: add `EncodeWith<T, C>` and `EncodeWithSet` to `upwell-format`.

## Tasks

- [x] **T1 — Secret and Live from upwell-secret and upwell-live** — done when: `just check` passes on `feat/reload/523/upwell-utils`
  - [x] **T1.1 — adopt upwell-secret and upwell-live** — tier: standard; files: `Cargo.toml`, `src/secret.rs`, `src/secret/**`, `src/reload/{live,binding,reloader,tests}.rs`, `src/managed/snapshot.rs`;
    done when: `just check` (already built in commits `400594d` and `a55c3b5`; `just check` passed on 2026-12-20)
  - [x] **T1.2 — amend the dependency rule** — tier: junior; files: `CLAUDE.md`;
    adds: replace the first sentence of the "No `upwell-*` dependencies, ever." bullet with "No
    dependency on the upwell framework's crates, ever. The standalone `upwell-utils` crates
    (`upwell-secret`, `upwell-live`, `upwell-format`) are allowed: they know nothing of upwell."
    Keep the rest of the bullet. done when: `git -C <worktree> diff CLAUDE.md` shows only that bullet changed
- [ ] **T2 — upwell-format core for aquifer and fast-http, and upwell-utils#5** — tier: standard; branch `feat/format/523/core` in upwell-utils; done when: `just check` and `just test` pass in that worktree
  - [ ] **T2.1 — ids, locations, errors and limits** — tier: standard; files: `crates/format/Cargo.toml`, `crates/format/src/id.rs`, `crates/format/src/error.rs`, `crates/format/src/error/tests.rs`, new `crates/format/src/limits.rs`, `crates/format/src/limits/tests.rs`, `crates/format/src/format.rs`, `crates/format/src/formats/mod.rs`, `crates/format/src/formats/{json,yaml,postcard}.rs`;
    adds: the `FormatId`, `Location`, `FormatError`, `Limits`, `IntRange`, `Format::LIMITS` and `Format::LENIENT` (default `false`) API in Approach → core.
    - `LIMITS` for `Json` (`non_finite: false`), `Yaml` and `Toml` (no null, `I64`, `root_map`), with the values copied from aquifer's `src/format/{json,yaml,toml}.rs` `Limits`.
    - upwell-utils#5: `formats/mod.rs` uses `Location::of_offset`, one `data_at(format, location, source)` helper, and one gated module in place of the repeated `cfg(any(...))`.
    tests:
    - `Location::new(0, 3)` → `None`;
    - `Location::of_offset(b"a\nbé c", 5)` → line 2, column 3;
    - `without_source().source()` → `None`;
    - `Display` with a path and a reason includes both, after the existing prefix;
    - `FormatId` ordering.
    done when: `cargo nextest run -p upwell-format --all-features`
  - [ ] **T2.2 — set lookups, reader/writer choice and negotiation** — tier: standard; depends on: T2.1; files: `crates/format/src/set.rs`, `crates/format/src/set/tests.rs`, new `crates/format/src/negotiate.rs`, `crates/format/src/negotiate/tests.rs`;
    copy: fast-http `crates/core/src/media/mod.rs` `negotiate` (read-only clone at `/tmp/claude-1000/s/384882565746/scratchpad/src-fast-http/fast-http`);
    adds:
    - `FormatSet::{extensions, media_types, limits, lenient}` per index;
    - the provided `find_reader`, `find_writer` and `negotiate`, as in Approach → core, replacing `find`, with every caller and test updated;
    - a public `negotiate(accept, len, media_types)` free function;
    - an out-of-range index → one `FormatError::unsupported` naming the set's first id, for single, tuple and `Cons` sets (upwell-utils#5).
    tests (a test-local lenient format `Loose`, with `LENIENT = true`, claiming `json` and `application/json`):
    - over `(Loose, Json)` and over `(Json, Loose)`, `find_reader(Key::Extension("json"))` → `Loose`'s index and `find_writer` → `Json`'s;
    - `negotiate(Some("application/json"))` over `(Loose, Json)` → `Some(1)`, and `negotiate(None)` → `Some(1)`;
    - `Some("application/yaml;q=0.5, application/json")` over `(Json, Yaml)` → `Some(0)`;
    - `Some("text/*")` → `None`;
    - `q=0` excludes a type;
    - a tie between strict formats goes to the earlier one.
    done when: `cargo nextest run -p upwell-format --all-features`
  - [ ] **T2.3 — EncodeWith** — tier: standard; depends on: T2.1; files: new `crates/format/src/encode_with.rs`, `crates/format/src/encode_with/tests.rs`;
    copy: `crates/format/src/set.rs` `EncodeSet` impls (`Nil`, `Cons`, single, tuples);
    adds: `EncodeWith<T, C>` with its blanket over `Encode`, and `EncodeWithSet<T, C>`, as in Approach → core; docs on the coherence limit.
    tests:
    - `Json` through `EncodeWith<_, ()>` equals `Encode`;
    - a test-local `Shout` format implements only `EncodeWith<String, Lang>` and reads the context;
    - an `EncodeWithSet` over `(Json, Shout)` dispatches by index.
    done when: `cargo nextest run -p upwell-format --all-features`
  - [ ] **T2.4 — TOML syntax reasons** — tier: standard; depends on: T2.1; files: `crates/format/src/formats/toml.rs`, new `crates/format/src/formats/toml/reason.rs`, `crates/format/src/formats/toml/tests.rs`;
    copy: aquifer `crates/aquifer-value/src/format/toml/reason.rs` (the fixed table, same entries);
    adds: syntax errors get `with_reason(reason(&error))`.
    tests: `"[a"` → kind `Syntax`, location line 1, and a reason from the table; a data error has no reason.
    done when: `cargo nextest run -p upwell-format --features toml`
  - [ ] **T2.5 — wiring and docs** — tier: standard; depends on: T2.2, T2.3, T2.4; files: `crates/format/src/lib.rs`, `crates/format/README.md`;
    adds:
    - exports of `Limits`, `IntRange`, `EncodeWith`, `EncodeWithSet` and `negotiate`;
    - README sections for each;
    - the README rule "a feature gates a dependency, not a concept";
    - a README example wrapping `Toml` in a unit type that claims `conf`.
    done when: `just check` and `just test`
- [ ] **T3 — config formats: JSON5, RON, sonic-json and Pretty** — tier: standard; depends on: T2; branch `feat/format/523/config-formats` in upwell-utils; done when: `just check` and `just test` pass, and CI's matrix runs none, each feature alone, and all
  - [ ] **T3.1 — contract: features, deps, modules, Enabled, CI matrix** — tier: standard; files: `Cargo.toml`, `crates/format/Cargo.toml`, `crates/format/src/lib.rs`, `crates/format/src/formats/mod.rs`, `crates/format/src/enabled.rs`, `crates/format/src/enabled/tests.rs`, `.github/workflows/ci.yml`, `justfile`, `crates/format/README.md`;
    adds:
    - features `json5`, `ron` and `sonic-rs`, with the deps from the table;
    - stub modules `json5`, `ron`, `sonic` and `pretty` that compile: unit types with `Format` impls from the table (`Json5`: `EXTENSIONS = &["json5", "json"]`, `MEDIA_TYPES = &["application/json5", "application/json"]`, `LENIENT = true`), and `LIMITS` from aquifer's `src/format/{json5,ron,sonic}.rs`;
    - `Pretty<F>(PhantomData<fn() -> F>)`;
    - `Enabled` in the new order (`SonicJson, Json, Json5, Toml, Yaml, Ron, Postcard`);
    - `enabled/tests.rs` asserting that `find_reader(Key::Extension("json"))` finds `Json5` when `json5` is on, and that `find_writer` finds `SonicJson` when `sonic-rs` is on and `Json` otherwise;
    - a CI and `justfile` feature matrix: none, each alone, all.
    done when: `cargo check -p upwell-format --all-features` and `cargo check -p upwell-format --no-default-features`
  - [ ] **T3.2 — Json5 and Ron** — tier: junior; depends on: T3.1; files: `crates/format/src/formats/json5.rs`, `formats/json5/tests.rs`, `crates/format/src/formats/ron.rs`, `formats/ron/tests.rs`;
    copy: `crates/format/src/formats/json.rs`;
    adds:
    - `impl<T: Serialize + ?Sized> Encode<T>` via `json5::to_string` / `ron::to_string`;
    - `impl<T: DeserializeOwned> Decode<T>` via a UTF-8 check, then `json5::from_str` / `ron::from_str`;
    - syntax errors located from the parser's position (`ron::error::SpannedError.position`, json5's error location), as `json.rs` does.
    tests: per format, a struct round trip; `"{"` → kind `Syntax` with a location; invalid UTF-8 → `Syntax`; `json5_reads_plain_json`: a JSON document with nested objects, arrays, strings with escapes, integers up to `i64::MAX`, floats, `true` and `null` decodes to an equal `serde_json::Value` through `Json5` and through `Json` (dev-dependency `serde_json`).
    docs: `Json5`'s doc comment says it reads everything JSON does. It is therefore `LENIENT`, claims `json` and `application/json`, is chosen to read them and is never chosen to write them while a strict JSON format is in the set.
    done when: `cargo nextest run -p upwell-format --features json5,ron,json`
  - [ ] **T3.3 — SonicJson** — tier: junior; depends on: T3.1; files: `crates/format/src/formats/sonic.rs`, `formats/sonic/tests.rs`;
    copy: `crates/format/src/formats/json.rs`, swapping `serde_json` for `sonic_rs` (`to_vec`, `from_slice`, `Error::line()`, `Error::column()`);
    tests: as T3.2.
    done when: `cargo nextest run -p upwell-format --features sonic-rs`
  - [ ] **T3.4 — Pretty** — tier: standard; depends on: T3.1; files: `crates/format/src/formats/pretty.rs`, `formats/pretty/tests.rs`;
    adds:
    - `impl<F: Format> Format for Pretty<F>` with `F`'s `ID`, `EXTENSIONS`, `MEDIA_TYPES`, `LIMITS` and `LENIENT`;
    - `impl<T, F: Decode<T>> Decode<T> for Pretty<F>`;
    - `Encode<T>`, each behind its format's feature, for:
      - `Pretty<Json>`: `serde_json::to_vec_pretty`;
      - `Pretty<SonicJson>`: `sonic_rs::to_vec_pretty`;
      - `Pretty<Ron>`: `ron::ser::to_string_pretty` with `PrettyConfig::default()`;
      - `Pretty<Toml>`: `toml::to_string_pretty`;
      - `Pretty<Yaml>`: the same as `Yaml`.
    tests: `Pretty<Json>` output contains a newline and an indent; decode delegates; the `ID` is the same.
    done when: `cargo nextest run -p upwell-format --all-features`
- [ ] **T4 — HTTP formats: form, CBOR, MessagePack, XML** — tier: standard; depends on: T3; branch `feat/format/523/http-formats` in upwell-utils; done when: `just check` (MSRV 1.86 for upwell-format) and `just test` pass
  - [ ] **T4.1 — contract** — tier: standard; files: `Cargo.toml`, `crates/format/Cargo.toml`, `crates/format/src/lib.rs`, `crates/format/src/formats/mod.rs`, `crates/format/src/enabled.rs`, `crates/format/src/enabled/tests.rs`, `.github/workflows/ci.yml`, `justfile`, `crates/format/README.md`;
    adds:
    - features `form`, `cbor`, `msgpack`, `xml` and `full` (every format, and `edit` once T5 lands), with the deps from the table;
    - stub unit types with `Format` impls from the table;
    - the `Enabled` tail;
    - `rust-version = "1.86"` on `upwell-format`;
    - the matrix entries.
    done when: `cargo check -p upwell-format --all-features`
  - [ ] **T4.2 — Form and Cbor** — tier: junior; depends on: T4.1; files: `crates/format/src/formats/form.rs`, `formats/form/tests.rs`, `crates/format/src/formats/cbor.rs`, `formats/cbor/tests.rs`;
    copy: `crates/format/src/formats/postcard.rs`;
    adds:
    - Form via `serde_urlencoded::to_string` / `from_bytes`; a failure is `Data`.
    - Cbor via `ciborium::into_writer(&value, &mut Vec)` / `from_reader(bytes)`. ciborium's `Error::Syntax(offset)` is `Syntax` at `Location::of_offset`; other failures are `Data`.
    tests: a round trip; garbage bytes → an error with the format's `ID`.
    done when: `cargo nextest run -p upwell-format --features form,cbor`
  - [ ] **T4.3 — MessagePack and Xml** — tier: junior; depends on: T4.1; files: `crates/format/src/formats/msgpack.rs`, `formats/msgpack/tests.rs`, `crates/format/src/formats/xml.rs`, `formats/xml/tests.rs`;
    copy: `crates/format/src/formats/postcard.rs`;
    adds: MessagePack via `rmp_serde::to_vec_named` / `from_slice`; Xml via `quick_xml::se::to_string` / `quick_xml::de::from_reader(bytes)`.
    tests: a round trip; garbage → an error with the format's `ID`.
    done when: `cargo nextest run -p upwell-format --features msgpack,xml`
- [ ] **T5 — edit: traits, Value, Rewrite, and the TOML, JSON-family and YAML editors** — tier: standard; depends on: T4; branch `feat/format/523/edit` in upwell-utils; done when: `just check` and `just test` pass, including `--features edit` alone and with every format
  - [ ] **T5.1 — contract: the edit module** — tier: senior (it sets the shared editing API: a serde Serializer into `Value`, the traits, and dispatch over sets); files: `Cargo.toml`, `crates/format/Cargo.toml`, `crates/format/src/lib.rs`, new `crates/format/src/edit/{mod,value,edits,set,rewrite}.rs` with `tests.rs` beside each;
    copy: aquifer `src/format/edit/{document,edits,set,rewrite}.rs` and `crates/aquifer-value/src/format/tree.rs` (`Raw`'s Deserialize, for `Value`'s);
    adds:
    - Approach → editing: the `edit` feature, `Value`, `to_value`, `Edit`, `Document`, `Edits`, `EditSet` (`Nil`, `Cons`, single, tuples) and `Rewrite<F>`;
    - `edit` added to `full` and to the CI feature matrix;
    - stub `edit/{toml,jsonc,yaml}.rs` modules declared behind `all(feature = "edit", feature = "<format>")`.
    tests:
    - `to_value` of a struct, a map with non-string keys (an error with the path), and `f64::NAN`;
    - `Edits`' `Debug` shows paths only;
    - `Rewrite<Json>` set and remove round trips;
    - `EditSet` dispatch by index, with an out-of-range index → `unsupported`.
    done when: `cargo nextest run -p upwell-format --features edit,json`
  - [ ] **T5.2 — TomlDocument** — tier: standard; depends on: T5.1; files: `crates/format/src/edit/toml.rs`, `crates/format/src/edit/toml/tests.rs`;
    copy: aquifer `src/format/toml/edit.rs` and its tests;
    adds: `impl Edit for Toml` and `TomlDocument` on `&Value`. Errors are `FormatError` with path and reason and no source.
    done when: `cargo nextest run -p upwell-format --features edit,toml`
  - [ ] **T5.3 — JsonDocument** — tier: standard; depends on: T5.1; files: `crates/format/src/edit/jsonc.rs`, `crates/format/src/edit/jsonc/tests.rs`;
    copy: aquifer `src/format/edit/jsonc.rs` and the JSON, JSON5 and sonic edit tests;
    adds: `impl Edit` for `Json`, `SonicJson` and `Json5` (each behind its feature), sharing `JsonDocument` through its `Dialect`. Every dialect opens with jsonc-parser's lenient parse options, and the dialect decides only what it writes (`LIMITS`). If jsonc-parser lacks an option that JSON5 syntax needs, report blocked with the missing option.
    tests:
    - a `.json` text with a comment and an unquoted key, edited through `Json`'s editor, keeps both and writes the new value as strict JSON;
    - setting `f64::INFINITY` through `Json`'s editor is an error with the path.
    done when: `cargo nextest run -p upwell-format --features edit,json,json5,sonic-rs`
  - [ ] **T5.4 — YamlDocument** — tier: standard; depends on: T5.1; files: `crates/format/src/edit/yaml.rs`, `crates/format/src/edit/yaml/tests.rs`;
    copy: aquifer `src/format/yaml/edit.rs` and its tests;
    adds: `impl Edit for Yaml`.
    done when: `cargo nextest run -p upwell-format --features edit,yaml`
- [ ] **T6 — the RON editor** — tier: standard; depends on: T5; branch `feat/format/523/ron-editor` in upwell-utils; files: new `crates/format/src/edit/ron/**`, `crates/format/src/edit/mod.rs` (module line);
  copy: aquifer `src/format/ron/edit/**` and its tests, moved with `&Value` in place of `&ConfigValue` and `FormatError` (path, reason, no source) in place of aquifer's errors; done when: `just check` and `cargo nextest run -p upwell-format --features edit,ron`
- [ ] **T7 — aquifer parses through upwell-format** — tier: senior; depends on: T1, T6; branch `refactor/format/523/parse`; starts once `upwell-format` 0.2.0 is on crates.io; done when: `just check` passes
  - [ ] **T7.1 — aquifer-value on upwell-format** — tier: senior (a cross-module change of public types, and the security rule on errors); files: `crates/aquifer-value/**`, workspace `Cargo.toml` (`upwell-format = "0.2"`);
    adds:
    - Approach → Parsing for aquifer-value: `Raw` extended, `ConfigFormats`, the free set functions (reading through `find_reader`, `writer_by_extension` through `find_writer`), the aquifer `Enabled`, and `ParseErrorKind::Syntax(FormatError)` through one redacting conversion;
    - the format files deleted;
    - re-exports of `Format`, `FormatId`, `FormatSet`, `Nil`, `Cons`, `Location`, `FormatError` and each format type at today's paths;
    - per-format tests that a syntax error's `source()` is `None`;
    - a test with a custom format defined in the test (a unit type with `upwell_format::Format` plus serde `Decode`) loading through `parse_by_extension`.
    Keep the existing aquifer-value tests passing, changing only what Accepted changes lists.
    done when: `cargo nextest run -p aquifer-value --all-features` and `cargo test --doc -p aquifer-value --all-features`
  - [ ] **T7.2 — root crate and macros follow** — tier: standard; depends on: T7.1; files: `Cargo.toml` (feature forwarding), `src/**` outside `src/format`, `src/format/mod.rs`, `crates/aquifer-macros/**`, `tests/**`;
    adds:
    - `S: FormatSet` → `S: ConfigFormats` on every bound;
    - `TemplateErrorKind::Syntax(FormatError)`;
    - the aquifer editors' syntax errors built as `FormatError::syntax(..).with_location(..).with_reason(..)` with no source (constructors only; the editors leave in T8);
    - `defaults!` on upwell's ids;
    - `lib.rs` re-exports at today's paths.
    done when: `just check`
- [ ] **T8 — render and edit through upwell-format** — tier: standard; depends on: T7; branch `refactor/format/523/render-edit`; done when: `just check` passes
  - [ ] **T8.1 — render on Pretty, EncodeSet and Format::LIMITS** — tier: standard; files: `src/format/mod.rs`, `src/format/render/**`, `src/format/{json,json5,ron,sonic,toml,yaml}.rs`;
    adds: Approach → Render and edit for render. The `Limits` walk reads `F::LIMITS`, and the per-format limits tables are deleted. `RenderError` is unchanged.
    tests: the existing render tests pass unchanged, and a writer error never appears as a `source`.
    done when: `cargo nextest run -p aquifer --all-features -E 'test(render)'`
  - [ ] **T8.2 — edit through upwell-format** — tier: standard; depends on: T8.1; files: `src/format/edit/**` (deleted), `src/format/{toml,yaml,ron}/**` (editors deleted), `src/reload/edit/**`, `src/write/**`, `src/lib.rs`, `Cargo.toml` (`write` forwards `upwell-format/edit`; `toml_edit`, `jsonc-parser` and `yaml-edit` removed);
    adds:
    - Approach → Render and edit for editing: `Edits` built from `Node`s, `EditSet` dispatch by index through `Key::Id`, `WriteErrorKind::Edit(FormatError)`, and the transaction re-reading through the reader for the file's extension;
    - a test: with `json5` on, editing a `.json` file that holds a comment keeps the comment, writes strict JSON and reads back;
    - re-exports of `Edit`, `Document`, `Edits`, `EditSet` and `Rewrite` from `upwell_format::edit` at today's paths;
    - an `Enabled: EditSet` compile-time assertion.
    done when: `just check`
- [ ] **Review** — `workflow:review` passes on the whole change

## Deviations

- **T1.2 edits `AGENTS.md`, not `CLAUDE.md`.** `CLAUDE.md` is a tracked symlink to `AGENTS.md`,
  so the bullet lives in `AGENTS.md`, and the done-when is `git diff AGENTS.md`. The bullet's
  second sentence also changes from "Aquifer never names upwell;" to "Aquifer never names the
  upwell framework;". Otherwise the bullet would contradict re-exporting `upwell_live` and
  `upwell_format` types, which is the amendment's whole purpose.
