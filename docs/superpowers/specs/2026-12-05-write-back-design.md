# Writing changed settings back to the config file (aquifer#65)

Status: draft, awaiting the owner's approval. No implementation starts before it is approved,
as with the triggers design (#32).

Names in the code sketches that do not exist in the crate today are **proposed**. Every proposed
item is listed in [New items](#new-items). Every other name was checked against
`release/stable-api` at `7a2a4b6`.

## Intent

An application can't save a setting the user changed at runtime back to the config file it
loaded from. A desktop app binds `[appearance]` (`mode`, `light_theme`, `dark_theme`) and the
user picks a theme. The app applies it live through a `Live<T>`, but the choice is lost on
restart. The workaround today is to show the user TOML to paste in by hand.

What exists today:

- `Render::render(&ConfigValue)` writes a **whole tree** as a document. Each string leaf is
  written as `ConfigStr::to_source`, so `${…}` placeholders stay source text.
- Nothing connects a render to a source. There is no way to say "set `appearance.light_theme`
  in the file this configuration reads".
- Rendering the merged tree would drop the comments, key order and layout the user wrote. It
  would also copy values from other layers (environment variables, bound defaults, other files)
  into the file.

This design adds a write-back API that edits **one file** of the plan in place, keeping
everything else in it, and then publishes the change through the reloader's usual
stage → validate → commit path.

## Owner decisions (binding)

From the coordinator, relaying the owner's decision on this design:

1. **Reading is required of every format; writing back is per format.** The owner first asked
   that every readable format also write back, then relaxed it while answering this design
   (2026-12-05): a format without write-back support simply can't be written back, and the
   trait bounds, not a runtime check, decide that. Every built-in format still gets an editor
   (TOML, YAML, JSON, JSON5, RON and sonic-rs JSON), because a built-in format without one
   would make `Enabled` stop being an `EditSet` whenever its feature is on, removing the write
   API for every other format; that would break "features only add API". Formatting is
   preserved wherever the format allows it.
2. **New dependencies are acceptable when needed.** Each one is still listed below with its
   name, why it is needed and how it is feature-gated, so the owner can sign off on each crate.
3. Where no good preserving editor exists, the design proposes either an in-crate
   span-preserving editor or a documented whole-document rewrite, and leaves the choice as an
   open question with a recommendation.
4. For a user-defined format, the design says whether write-back is required or opt-in, and how
   the static `FormatSet` guarantees that every enabled built-in format can write.

## Goals

- `reloader.edit_file(|doc| { doc.set("appearance.mode", "dark")?; Ok(()) })?` changes the
  file, keeps its comments, key order, layout and unrelated keys, and updates every `Live<T>`
  bound under `appearance` before it returns.
- **One source only.** An edit changes exactly one file. It never copies a value from the
  environment, a bound default, an overlay or another file into it.
- **Atomic.** The file is replaced by a rename of a fully written temporary file in the same
  directory. A reader never sees half a file, and a watching `ReloadDriver` sees one change.
- **Validated like any reload.** The edit is staged with the same `StagedReload` a hand edit
  goes through, so an edit that a bound type rejects fails in the same way. Unlike a hand edit,
  a rejected edit never reaches the disk.
- **Typed errors**, kept apart: no writable source, a path that crosses a non-table, a value the
  format cannot represent (`RenderError`, reused), a secret, a placeholder in the way, a
  conflicting change on disk, and I/O.
- **Secrets are never written.** A path that a bound type declares as `Secret<T>` cannot be set.
- **Typed sugar:** `reloader.write_section(&appearance)?` for a `ConfigPath + Serialize` type,
  writing only the leaves that changed.
- **Static dispatch.** The editor is found by recursing through the reloader's format set `S`,
  as parsing and rendering are. No runtime list of formats, no `dyn` format.
- **Every built-in format writes.** Whenever `write` is on, `Enabled` is statically an
  `EditSet` under every combination of format features.

## Non-goals

- Writing to non-file sources: environment variables, `Memory` documents, custom sources.
- Writing to several files in one edit. An edit has exactly one target.
- Addressing array items (`servers[0].port`) or keys that contain a dot. Paths are the dotted
  property paths `ConfigOverlay::set` accepts. An array is replaced whole.
- A manager-level, non-reloading write (`ConfigManager::edit_file`). See open question 8.
- Cross-process file locking. Editors and humans don't honour advisory locks, so aquifer detects
  a conflicting change instead of preventing it (see [Concurrency](#concurrency-and-staleness)).
- Changing how loading, merging, placeholder resolution or reloads work.

## Constraints

- **Features only add API.** Everything here is behind a new `write` feature. Turning it on
  changes no existing signature or behaviour.
- **Heavy dependencies go to companion crates; light ones are additive features.** The editors
  proposed below are small-to-moderate and sit behind `write` (see
  [Dependencies](#dependencies)).
- **Static, type-level dispatch** (the owner's review of #38 and of stack #50): the format set
  is a type parameter everywhere, and a lookup recurses through its types.
- **No value in any message.** Errors and logs name paths, keys, formats and failure kinds,
  never a value, since values often hold credentials (#9). A wrapped editor's own error is
  dropped, as `render_with` drops a serializer's error today.
- The core stays synchronous and runtime-agnostic. Writing uses only `std`.

## Approaches

### 1. Which file an edit targets

- **A. Writable sources, marked by the application (recommended).**
  - `File::writable()` and `Files::writable()` mark a source as one the application may
    write. A plan records each writable source it requests, present or absent, as a *write
    target*.
  - The default target is the highest-precedence writable file that exists. When none exists,
    it is the first writable file the plan requested, which is then created.
  - `edit_file_at(path, …)` picks another write target explicitly.
  - This is the only option that handles the desktop case safely: a shipped, read-only
    `/usr/share/app/config.toml` below an optional `~/.config/app/config.toml` that does not
    exist yet. Only the user file is marked, so it is created on first save, and the shipped
    file is never touched.
- **B. Infer it: the highest-precedence `Origin::File` layer.** There is no marking. In the
  desktop case above, before the user file exists, it writes into the shipped file (or fails
  with a permission error). It can never create a file, because absent files are not layers.
- **C. An explicit path on every call.** This is safe, but every caller repeats the plan's
  layout, and nothing stops a path the plan never reads, whose write no reload would pick up.

**"Holds the key, or should hold it".** The issue suggests picking the file that holds each key.
That spreads one edit over several files, and a key held by no file still needs a default
target. With A, one target per edit is enough: the target is the writable file with the highest
precedence, so a value written there wins over every lower file that holds the same key. When a
layer above it still wins (an environment variable, an overlay), the report lists the path as
*shadowed* instead of silently doing nothing.

### 2. What the edit closure sees

- **i. A format-neutral recorder, replayed onto the format's editor (recommended).**
  - The closure gets a concrete `FileEdit`. It records `set` and `remove` operations and checks
    each one at once against the file's own tree: not-a-table, secrets, placeholders,
    representability.
  - After the closure returns, the recorded edits are replayed onto the format's preserving
    document, found statically through `S`.
  - A closure cannot be generic, so the alternatives need erasure; this one needs none.
- **ii. `&mut dyn Document`.** The closure would hold a trait object per format: a `dyn`
  format in all but name, which the owner's rulings exclude.
- **iii. A generic visitor trait instead of a closure** (`trait Editor { fn edit<D:
  Document>(…) }`). It is static, but every call site needs a named type instead of a closure.

### 3. Validate before or after writing

- **a. Stage first, write only if the stage succeeds (recommended).**
  - The reloader stages a reload in which the target file reads as the edited text. That is the
    same `StagedReload` a hand edit produces: same plan run, same binding validation, same
    errors.
  - Only a successful stage writes the file and commits.
  - A rejected edit leaves the file untouched, so the next start does not fail on it.
- **b. Write, then reload.** This is literally how a hand edit is handled. A rejected edit then
  stays on disk, and the application fails at its next start.

See open question 9.

### 4. Where the API lives

- **a. On `Reloader<S>` (recommended).** It owns the committed state, the generation, the
  bindings and the stage/commit path, and every clone shares them. Upwell's `AppRuntime` wraps a
  `Reloader`, so upwell gets the API through it (#14).
- **b. Also on `ConfigManager<S>`, taking `&mut self`.** It would write the file and re-run the
  plan in place. It has no bindings to validate and no generation to protect, so it is a
  different, weaker operation under the same name. See open question 8.

## Design

### Write targets: which files may be written

```rust
/// A file an application may write settings back to, and the format it is read with.
/// (proposed, `write`)
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct WriteTarget {
    /// The file, as the plan names it.
    pub path: PathBuf,
    /// The format its source reads it with.
    pub format: FormatId,
}

pub trait Source: Send + Sync + 'static {
    // origin, read, presence, watch: unchanged

    /// The file a write-back may edit for this source. Defaults to none. (proposed, `write`)
    #[cfg(feature = "write")]
    fn write_target(&self) -> Option<WriteTarget> {
        None
    }
}

#[cfg(feature = "write")]
impl<S: FormatSet> File<S> {
    /// This file, as one the application may write settings back to. (proposed)
    #[must_use]
    pub fn writable(self) -> Self;
}

#[cfg(feature = "write")]
impl<N: Narrowing> Files<N> {
    /// These files, as ones the application may write settings back to. A search marks every
    /// file it tries. (proposed)
    #[must_use]
    pub fn writable(self) -> Self;
}

#[cfg(feature = "write")]
impl<S: EditSet> Reloader<S> {
    /// Where an edit without a path writes: the writable file with the highest precedence that
    /// is present, else the first writable file the plan requested. `None` when the plan
    /// requests no writable file. (proposed)
    pub fn write_target(&self) -> Option<WriteTarget>;

    /// Every writable file of the committed run, present or not, in merge order. (proposed)
    pub fn write_targets(&self) -> Vec<WriteTarget>;
}
```

- **`File::write_target`** returns the file's path and the `FormatId` of the format that reads
  it. With `Pick::Extension`, that is the format of `S` that claims the extension. With
  `Pick::First`, it is the set's first format. This needs two new `FormatSet` methods,
  `id_by_extension(extension) -> Option<FormatId>` and `first_id() -> Option<FormatId>`, which
  recurse through the set as `parse_by_extension` and `parse_first` do (proposed).
- **The engine records the candidates (my call).**
  - Each `Read` keeps its source's write target.
  - `Layers::layer` records a target when its probe is layered, as present or absent. An absent
    optional file is recorded at the position where it would have merged. A probe that is never
    layered is no candidate.
  - `Run`, `Discovered` and the reloader's `State` carry the list beside `origins` and `watch`.
    So the committed state says where an edit goes, and a reload that creates or deletes a file
    moves the default target, as it moves the watch hints.
- **The default target (my call).**
  - It is the topmost present candidate. When no candidate is present, it is the first
    candidate in merge order.
  - For a writable `Files::new(dir, "config")` search where no file exists yet, that is
    `config.<first extension of the set>`: `config.toml` with the default features.
- **`ProfilePlan` (my call, open question 1).**
  - A writable root `Files` makes the root writable, or the root the environment selected,
    since that file replaces the root.
  - Profile files and includes don't inherit the mark: they are deployment overrides, and
    settings go to one predictable file. A setting that a profile overrides is reported as
    shadowed.
- **`edit_file_at(path, …)`** accepts only a path among `write_targets()`, compared as the plan
  names it. Any other path is `WriteErrorKind::NotWritable`. The written file must be one the next
  reload reads, or the edit could never be committed.

### The per-format editor

```rust
/// A format that writes an edit back into a document of its own. (proposed, `write`)
///
/// Opt-in, like `Render`: a format that does not implement it cannot be edited, and a set
/// containing it is not an `EditSet`, so the edit API does not exist on that reloader.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot write settings back",
    note = "implement `aquifer::format::Edit` for it; `type Document = Rewrite<Self>` rewrites whole documents with its `Render` impl"
)]
pub trait Edit: Format {
    /// A document of this format, open for editing.
    type Document: Document;

    /// Opens `text` for editing. An empty text is a new, empty document.
    fn open(text: &str) -> Result<Self::Document, TemplateError>;
}

/// A document open for editing. Paths are key segments from the root; every segment but the
/// last names a table, or a table to create. (proposed, `write`)
pub trait Document {
    /// Sets the node at `path` to `value`, creating missing tables. String leaves are written
    /// as `ConfigStr::to_source`, as `Render` writes them.
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError>;

    /// Removes the node at `path`. `false` when it was absent.
    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError>;

    /// The edited text.
    fn finish(self) -> Result<String, WriteError>;
}

/// A format set whose formats all `Edit`. The format whose id a write target names edits it.
/// (proposed, `write`)
pub trait EditSet: FormatSet {
    /// Applies `edits` to `text` with the format of the set whose id is `format`, or `None`
    /// when no format of the set has that id.
    fn edit(format: FormatId, text: &str, edits: &Edits) -> Option<Result<String, WriteError>>;
}

impl EditSet for Nil { /* None */ }

impl<H: Edit, Tl: EditSet> EditSet for Cons<H, Tl> {
    fn edit(format: FormatId, text: &str, edits: &Edits) -> Option<Result<String, WriteError>> {
        if H::ID == format {
            return Some(edits.apply::<H>(text));
        }

        Tl::edit(format, text, edits)
    }
}

/// A single editing format is an edit set of one.
impl<F: Edit> EditSet for F { /* <Cons<F, Nil>>::edit */ }

// tuples of up to six, by a macro, as `tuple_set!` and `tuple_render_set!` do

/// A document rewritten whole: the file's own tree, with the edits applied, rendered by `F`.
/// It keeps every key of the file and adds nothing from other layers, but loses comments and
/// layout. (proposed, `write`)
pub struct Rewrite<F> { /* tree: ConfigValue, format: PhantomData<fn() -> F> */ }

impl<F: Render> Rewrite<F> {
    pub fn open(text: &str) -> Result<Self, TemplateError>;
}

impl<F: Render> Document for Rewrite<F> { /* tree surgery; finish = F::render */ }
```

- **Dispatch recurses through the set's types.** It compares `H::ID` with the target's id, as
  `parse_by_extension` compares extensions. There is no table, no `dyn` format and no
  conversion from a set to a value.
- **`Edits`** is the opaque, proposed list a `FileEdit` records. `apply::<H>` is crate-private:
  it opens `H::Document`, replays the edits, and finishes.
- **A target outside the set.** A `Files::formats::<T>()` search over a format outside the
  reloader's `S` gets `WriteErrorKind::NotInSet { path, format }`. This never happens for a
  built-in format, which is always in `Enabled` when its feature is on. It only happens for a
  third-party format left out of the manager's set (my call: add it to the set).

#### The static guarantee

- **Every built-in format implements `Edit` whenever `write` is on.** Each impl sits in that
  format's own feature-gated module, beside its `Render` impl, behind `cfg(feature = "write")`.
  So `Toml: Edit` holds exactly when `Toml` exists and `write` is on, and so on for each format.
- **`Enabled` is therefore an `EditSet` under every feature combination.** Each step of the
  `enabled_chain!` alias is a `Cons` of editing formats, a single editing format, or `Nil`.
- A compile-time assertion in `format::edit` pins it, so removing an impl fails the build:

  ```rust
  #[cfg(feature = "write")]
  const _: () = {
      const fn edits<S: EditSet>() {}
      edits::<Enabled>()
  };
  ```

  `just features` gains `write`. `just lint` and `just test` run with all features. Together
  with the per-module impls, this covers both "no format" and "every format".
- **User-defined formats opt in (my call, open question 10).**
  - `Edit` is a separate trait, as `Render` is, so a third-party `Format` keeps compiling
    unchanged.
  - A reloader over `Cons<MyFormat, Enabled>` has `edit_file` only once `MyFormat: Edit`.
    Otherwise the call is a compile error carrying the `on_unimplemented` note above, never a
    runtime "unsupported".
  - A format that renders opts in with two lines, `type Document = Rewrite<Self>` and an `open`
    that calls `Rewrite::open`.

### Format support

Every built-in format writes. Whether it also **preserves** the file is decided per format:

| Format | Feature | Editor | Preserves | New dependency |
| --- | --- | --- | --- | --- |
| `Toml` | `toml` | `toml_edit::DocumentMut` | comments, order, layout, table style (standard, inline, dotted) | `toml_edit` |
| `Json` | `json` | `jsonc_parser::cst` with strict options | whitespace, order, layout | `jsonc-parser` (`cst`) |
| `SonicJson` | `sonic-rs` | the same JSON CST editor, verified by `sonic-rs` | as `Json` | `jsonc-parser` (shared) |
| `Json5` | `json5` | `jsonc_parser::cst` with its JSON5 options | comments, order, layout, quote style of untouched keys | `jsonc-parser` (shared) |
| `Yaml` | `yaml` | `yaml_edit::Document` | comments, order, layout, block or flow style | `yaml-edit` |
| `Ron` | `ron` | an in-crate span-preserving editor (recommended) or `Rewrite<Ron>` | comments, order, layout (editor); nothing (rewrite) | none |

How each was chosen, from crates.io (`cargo search`, `cargo info`) and the fetched sources; there
was no web access:

- **TOML: `toml_edit` 0.25.**
  - It is the toml-rs project's format-preserving editor, the same project as the `toml` crate
    already in use. It shares `toml_parser`, `toml_writer`, `toml_datetime` and `winnow` with
    `toml` 1.2, so it adds only `toml_edit`, `indexmap`, `hashbrown` and `equivalent`.
  - License MIT OR Apache-2.0; MSRV 1.85, below the crate's 1.91.
  - Considered and rejected: `toml-spanner` (spans, but no editing API).
- **JSON, sonic-rs JSON and JSON5: `jsonc-parser` 0.34 with its `cst` feature.**
  - It is dprint's parser. Its CST keeps every comment and every piece of whitespace, and it can
    set, append, insert and remove properties and array items.
  - It has no dependencies with default features, its license is MIT, and it uses edition 2024.
    `just msrv` must confirm that it builds on 1.91.
  - Its `ParseOptions` (0.34.2 source) cover JSON5's comments, unquoted keys, trailing commas,
    single quotes, hexadecimal numbers, unary plus, bare decimal points, `Infinity`/`NaN`, and
    JSON5 escapes with line continuations. For `.json` the editor turns those options off. The
    reading parser re-checks the output anyway (see [Verification](#verification)).
  - Considered and rejected: `json5format` (Google: it reformats the whole document, it is
    BSD-3-Clause, which `deny.toml` does not allow, and it pulls in `regex` and `lazy_static`),
    and `json-patch` (no format preservation).
- **YAML: `yaml-edit` 0.3, without default features.**
  - It is a lossless rowan-based parser and editor, with mapping `set`/insert/remove.
  - With `default-features = false` it adds only `rowan` and its small dependencies (`countme`,
    `rustc-hash`, `text-size`, and `hashbrown` 0.14, a second hashbrown version, which
    `deny.toml` reports as a warning). License Apache-2.0 (allowed); MSRV 1.70.
  - Risk: it is pre-1.0 with one maintainer, and its parser is not `serde_yaml_ng`'s.
    Verification catches any divergence, and an alias or anchor it cannot edit in place is a
    `WriteErrorKind::Shape`, never a silent change.
  - Considered and rejected: `yamlpatch` (zizmor; tree-sitter, so a C build dependency, which is
    heavy), `yaml-splice` (top-level keys only), and `oneyaml` / `yaml-rt-core` (not
    assessable without the web; open question 5 can revisit them).
- **RON: no suitable crate.**
  - `ron-edit` 0.2 describes itself as "very much WIP" and has no editing API.
  - `ronin-core` 0.1 is an application's internal crate.
  - `ron` 0.12 exposes no node spans to edit at.
  - Hence open question 4: an in-crate editor (recommended) or `Rewrite<Ron>`.

**The in-crate RON editor (recommended).**

- **Scope.** A lexer for RON's tokens: comments (including nested block comments), strings,
  raw strings, chars, numbers, identifiers including `r#`, punctuation, and the
  `#![enable(…)]` header.
- **Locating.** A structural pass finds the byte span of the value at a path, through maps
  (`{ "key": … }`) and structs, named or anonymous (`Name(field: …)`, `(field: …)`).
- **Splicing.**
  - `set` replaces the span with `Ron::render` of the new value.
  - A new key goes after the last entry, with indentation and comma style taken from its
    siblings: as `field: value` in a struct, or as `"key": value` in a map.
  - `remove` deletes the entry and its separator.
- **Size and verification.** It is about 600–700 lines. It is verified like every editor.
- It could later serve JSON and JSON5 too, replacing `jsonc-parser` (open question 6).

### The edit closure: `FileEdit`

```rust
/// The edits to one config file, checked as they are recorded against the file's own tree.
/// (proposed, `write`)
pub struct FileEdit<'a> { /* target, the file's tree, Edits, the guard (secrets, policy) */ }

impl FileEdit<'_> {
    /// The file this edit writes.
    pub fn target(&self) -> &WriteTarget;

    /// The node at `path` in this file alone, as written: placeholders unresolved, nothing
    /// from other layers, and this edit's earlier operations applied.
    pub fn get(&self, path: &str) -> Option<&ConfigValue>;

    /// Sets `path` to `value`, serialized into the tree. A string is a literal: a `$` in it is
    /// written escaped, so it never becomes a placeholder.
    pub fn set<T: Serialize + ?Sized>(&mut self, path: &str, value: &T) -> Result<(), WriteError>;

    /// Sets `path` to a raw tree, placeholders included, such as
    /// `ConfigValue::parsed_str("${HOME}/themes")?`.
    pub fn set_value(&mut self, path: &str, value: ConfigValue) -> Result<(), WriteError>;

    /// Removes `path` from this file. `false` when the file does not hold it.
    pub fn remove(&mut self, path: &str) -> Result<bool, WriteError>;

    /// Lets later `set`s replace a `${…}` template in the file instead of failing with
    /// `WriteErrorKind::Templated` (open question 7).
    pub fn replace_templates(&mut self) -> &mut Self;
}
```

Each operation is checked when it is recorded, so `?` stops the closure at the first bad one:

1. **The path.** Dotted segments of `[A-Za-z0-9_-]`, the rule of `ConfigOverlay::set`.
   Otherwise `WriteErrorKind::InvalidPath`.
2. **Tables.** Every ancestor in the file's tree is a table or absent. Otherwise
   `WriteErrorKind::NotATable { path, at }`, where `at` names the first non-table ancestor.
3. **Secrets.** See [Secrets](#secrets).
4. **Placeholders.** See [Placeholders](#placeholders).
5. **Representability.** The value passes the format's `Limits`, the checks `Render` already
   runs, such as no null in TOML and integers within `i64`. Otherwise `WriteErrorKind::Render`
   with the existing `RenderError` (format, path, kind).

The checked edit is applied to the recorder's copy of the file's tree, which becomes the
*expected tree* for verification.

- **`set` takes `impl Serialize` (my call).** A crate-private serializer into `ConfigValue`
  (proposed `value::to_value`) builds the node.
  - Strings become `ConfigStr::literal`, so user input such as a theme name containing `${…}`
    can't inject a placeholder that resolves an environment variable into a value the app later
    shows.
  - A serializer error is reported as `WriteErrorKind::Serialize { path }`, without its message,
    which may quote the value.
- **The closure's error type is the caller's (my call).** `edit_file` takes
  `FnOnce(&mut FileEdit<'_>) -> Result<(), E>` with `E: From<WriteError>` and returns
  `Result<WriteReport, E>`, so an application can bail out with its own error.
- **The closure runs exactly once.** It is never retried (see
  [Concurrency](#concurrency-and-staleness)).

### The edit transaction

```rust
#[cfg(feature = "write")]
impl<S: EditSet> Reloader<S> {
    /// Edits the default write target, then commits the reload that reads it. (proposed)
    pub fn edit_file<E, F>(&self, edit: F) -> Result<WriteReport, E>
    where
        E: From<WriteError>,
        F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>;

    /// Like `edit_file`, on the write target at `path`. (proposed)
    pub fn edit_file_at<E, F>(&self, path: &Path, edit: F) -> Result<WriteReport, E>
    where
        E: From<WriteError>,
        F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>;

    /// Records and validates an edit without writing it: `target` is a write target's path, or
    /// `None` for the default. (proposed)
    pub fn stage_edit<E, F>(&self, target: Option<&Path>, edit: F) -> Result<StagedEdit<S>, E>
    where
        E: From<WriteError>,
        F: FnOnce(&mut FileEdit<'_>) -> Result<(), E>;

    /// Writes the leaves of `value` that differ from the committed value at `T::PATH`.
    /// (proposed)
    pub fn write_section<T: ConfigPath + Serialize>(&self, value: &T) -> Result<WriteReport, WriteError>;
}

/// An edit that is recorded, verified and staged, but not yet written. (proposed, `write`)
#[must_use = "a staged edit writes nothing until it is committed or written"]
pub struct StagedEdit<S = Enabled> { /* target, old and new text, StagedReload<S>, lock guard */ }

impl<S: EditSet> StagedEdit<S> {
    /// The file it writes.
    pub fn target(&self) -> &WriteTarget;

    /// The reload that committing publishes: `changed()`, `value::<T>()`, `get::<T>()`.
    pub fn staged(&self) -> &StagedReload<S>;

    /// Writes the file atomically and commits the staged reload.
    pub fn commit(self) -> Result<WriteReport, WriteError>;

    /// Writes the file atomically and drops the staged reload, for a framework whose own
    /// reload, run by its driver, picks the change up.
    pub fn write(self) -> Result<WriteTarget, WriteError>;
}

/// What an edit did. (proposed, `write`)
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WriteReport {
    /// The file written.
    pub target: WriteTarget,
    /// Whether the file was created.
    pub created: bool,
    /// Whether the text changed. An edit that changes nothing writes and reloads nothing.
    pub written: bool,
    /// The reload that published the edit.
    pub reload: ReloadSummary,
    /// The edited paths whose merged value is still not the written one, because a layer above
    /// the file (an environment variable, an overlay, a profile file) overrides them.
    pub shadowed: Vec<String>,
}
```

`edit_file` is `stage_edit(None, edit)?.commit()`. Step by step:

1. **Lock.** Take the reloader's edit lock (a `Mutex<()>` in `Shared`), so edits within one
   process run one at a time. Reads, binds and reloads take no lock, as today.
2. **Target.** Resolve it from the committed state's write targets. With none, the error is
   `NoWritableSource`; with a path that isn't one, `NotWritable`.
3. **Read.** Read the file's text. An absent file is an empty document to create. A file that
   does not parse is `WriteErrorKind::Parse`: nothing edits a document it cannot read.
4. **Record.** Run the closure on a `FileEdit` over `F::parse(text)`, where `F` is the target's
   format.
5. **Edit.** Call `S::edit(target.format, text, &edits)`. The format's `Document` produces the
   new text.
6. **Verify.** See [Verification](#verification).
7. **Stage.** Call a crate-private `StagedReload::prepare` with a read override: while the plan
   runs, a source whose write target is this path reads the verified tree instead of the disk.
   This is the normal re-read, plan and bindings validation, so an edit that a bound type
   rejects fails here with `WriteErrorKind::Rejected(ReloadError)`, and nothing is written.
8. **`StagedEdit::commit`.**
   1. Check that the file on disk still holds the text read in step 3. Otherwise it is
      `Conflict`.
   2. Write it atomically.
   3. Commit the staged reload.
   4. If the commit is `ReloadError::Stale` because another reload got in first, run
      `Reloader::reload()`, as a watcher would. The disk is the source of truth, and the file
      now holds the edit. If that reload fails, the error is `WriteErrorKind::Reload { target,
      source }`, which means "written, not published", the state a broken hand edit leaves.
   5. Compute `shadowed`: every set leaf whose node in the committed merged tree is not the
      written one.

**`write_section`** is an edit of the default target.

- It serializes `value` with `to_value`, and serializes the committed `T` at `T::PATH` (read with
  `Reloader::get`) the same way.
- It sets each leaf where the two differ, and removes a leaf that `value` no longer has.
- A leaf that is unchanged is not written. So a value that comes from the environment, a
  default or a resolved placeholder is never copied into the file, and a `${PORT}` template
  stays as long as the port is unchanged.
- A `Secret<T>` field cannot be serialized (no `Serialize` impl, by #9's ruling), so a type
  with one must mark it `#[serde(skip_serializing)]`. It is then never written.

### Verification

- After editing, the new text is parsed with the **reading** format, `F::parse(new_text)`.
- The result must equal the expected tree that the recorder built.
- The comparison ignores table key order, because TOML reads tables sorted, and treats NaN as
  equal to NaN.
- A mismatch is `WriteErrorKind::Verify { target }`, and nothing is written.

This makes every editor, third-party ones included, unable to write something the reader would
see differently: a YAML alias, an editor bug, or a parser disagreement between `jsonc-parser`
and `serde_json`. It costs one extra parse of one file.

### Placeholders

The file holds `theme = "${THEME:light}"` and the user picks `dark`.

- **Refuse by default (recommended, open question 7).** `set` returns
  `WriteErrorKind::Templated { path }`. `doc.replace_templates()` opts in to replacing the template
  with the literal for the rest of the edit.
  - Silently replacing it disconnects an override that an operator wired up deliberately. After
    the edit, `THEME` no longer has any effect, and nothing says so.
- *Replace silently.* This is simpler, and matches "the user set a value". It causes the
  disconnect above.
- *Write through the placeholder.* An environment variable can't be written, and following
  `${app.other.path}` would edit a different key than the one asked for. Rejected.

`write_section` never reaches a template unless the value at that leaf changed. It follows the
same policy, and gets the same opt-in through a proposed `write_section_with(value, policy)` if
the owner wants one (not in the first PR).

### Secrets

The set of secret paths is built from the declared shapes of every type the reloader knows:

- the manager's registered bindings (the `describe` field of each `ConfigBinding`);
- the reloader's live bindings (the crate-private `Binding` trait gains `describe()`, returning
  `schema::config_value_schema::<T>()`).

The walk goes through `ValueSchema::Config` shapes:

- A `FieldSchema` with `secret: true` adds `binding.path + "." + field.name`.
- Nested config types and `Optional` recurse.
- A `flatten` field keeps its parent's prefix.
- Struct variants of enums add their fields.
- `Map` values add a `*` segment that matches any key.

A `set` is refused with `WriteErrorKind::Secret { path }` when its path is a secret path, lies
below one, or writes a table containing one. `remove` is allowed (my call): removing a secret
from a file never writes it.

Limits, documented on the method:

- Only fields that `#[derive(Config)]` marked are known. A hand-written `ConfigProperties`
  traces through serde, and `Secret<T>` deserializes exactly like `T`, so tracing cannot see
  it.
- Detecting it through a serde hook (`deserialize_newtype_struct("Secret", …)`) would change
  how `Secret<T>` reads in RON, where newtype structs have their own syntax. Rejected.
- A secret at a path no bound type declares is not known.

### Concurrency and staleness

| Race | What happens |
| --- | --- |
| Two edits in one process | The edit lock serializes them; the second reads the first's result. |
| A hand edit of the target between read (step 3) and write | `Conflict { target }`; nothing written. The caller decides whether to run the edit again on the new text. |
| A hand edit in the window between the content check and the rename | Lost: the rename replaces it. The window is a compare plus one `rename`; closing it needs locks that editors don't honour. Documented. |
| Another reload commits between stage and commit | `Stale` → `reload()` publishes the disk state, which includes the edit. `reload.changed` may then be `0`, because the other reload already published it. |
| A watching driver | It sees the rename of the target (the temporary file's name is not a hinted file, so the filter ignores it), debounces, reloads, and finds the committed state unchanged: an empty commit, no new generation. |

- **`Conflict` is not retried automatically (my call).** The closure may have side effects,
  and running it twice would surprise the caller. `Reloader::reload` retries `Stale` because it
  has no closure. Open question 11.

### The atomic write

- **The temporary file** is `.<file name>.<pid>.<counter>.aquifer-tmp`, in the target's
  directory, so the rename never crosses a file system. It is created with `create_new`, written,
  and `sync_all`ed.
- **Permissions.** An existing file's permissions are copied onto the temporary file, so a
  `0600` file stays `0600`. Ownership is not copied; if the process runs as another user, the
  owner changes. Documented.
- **Rename.** `std::fs::rename` replaces the target. On unix the directory is then `fsync`ed
  (best effort). On Windows, `rename` replaces through `MoveFileExW`; a target that another
  process holds open without delete sharing fails with an I/O error.
- **Symlinks.** A target that is a symlink is resolved first, and the real file is replaced,
  so a dotfile manager's link keeps pointing at it (my call). A read-only target, such as one
  in the Nix store, fails with `WriteErrorKind::Io`.
- **Creating a file** also creates its missing parent directories (`~/.config/app/`).
- **Failure.** On any failure the temporary file is removed, and the target is untouched.

### Errors

```rust
/// A failed write-back: one pointer wide, like `ConfigError` since #68, so
/// `Result<_, WriteError>` stays cheap and a caller's error can hold one by value.
/// (proposed, `write`)
pub struct WriteError(Box<WriteErrorKind>);

impl WriteError {
    pub fn kind(&self) -> &WriteErrorKind;
    pub fn into_kind(self) -> WriteErrorKind;
}
// From<WriteErrorKind>; Display, Debug and source() delegate to the kind.

/// Why a write-back failed. Messages name paths, keys and formats, never a value.
/// (proposed, `write`)
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteErrorKind {
    #[error("the configuration has no writable file")]
    NoWritableSource,
    #[error("'{}' is not a writable file of this configuration", .path.display())]
    NotWritable { path: PathBuf },
    #[error("no format of the set reads '{}' ({format})", .path.display())]
    NotInSet { path: PathBuf, format: FormatId },
    #[error("invalid property path '{path}'")]
    InvalidPath { path: String },
    #[error("cannot write '{path}': '{at}' is not a table")]
    NotATable { path: String, at: String },
    #[error("'{path}' holds a secret and cannot be written")]
    Secret { path: String },
    #[error("'{path}' is a placeholder template in the file")]
    Templated { path: String },
    #[error("cannot serialize the value for '{path}'")]
    Serialize { path: String },
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error("cannot edit '{path}' in place: {reason}")]
    Shape { path: String, reason: &'static str },
    #[error("failed to parse '{}'", .path.display())]
    Parse { path: PathBuf, #[source] source: TemplateError },
    #[error("the edited '{}' does not read back as the edit", .target.path.display())]
    Verify { target: WriteTarget },
    #[error("'{}' changed on disk during the edit", .target.path.display())]
    Conflict { target: WriteTarget },
    #[error("the edit was rejected and not written")]
    Rejected(#[source] ReloadError),
    #[error("'{}' was written, but reloading it failed", .target.path.display())]
    Reload { target: WriteTarget, #[source] source: ReloadError },
    #[error("failed to write '{}'", .path.display())]
    Io { path: PathBuf, #[source] source: std::io::Error },
}
```

- `WriteError` follows `ConfigError`'s shape from #68 (`io::Error`-style, a size test pins it
  to one pointer), so the many variants below never make the error itself large.
- The issue's four categories map onto these variants:
  - no writable source: `NoWritableSource`;
  - a path that is not a table: `NotATable`;
  - an unrepresentable value: `Render`, with the existing `RenderError`;
  - I/O: `Io`.

  The other variants split the new failure modes this design adds.
- `WriteError` joins the error-ownership table. Its owner is the write module.
- **Logs.** One `debug` line per edit under target `aquifer` (`path`, `format`, `created`,
  `written`, `generation`), and a `warn` for `Reload`. Values are never logged.

### Worked example

```rust
use aquifer::{ConfigManager, Files, Reloader};

let manager = ConfigManager::builder()
    .plan(Files::exact("/usr/share/app/config.toml"))
    .plan(Files::new(user_config_dir, "config").writable())   // `writable` is proposed
    .env("APP_")
    .load()?;
let reloader = Reloader::new(manager);
let appearance = reloader.bind_declared::<Appearance>()?;

// The user picks a theme in the settings screen.
let report = reloader.edit_file(|doc| {                       // proposed
    doc.set("appearance.mode", "dark")?;
    doc.set("appearance.dark_theme", "Catppuccin Mocha")?;
    Ok::<_, aquifer::WriteError>(())                          // `WriteError` is proposed
})?;

assert_eq!(appearance.get().mode, Mode::Dark);
if !report.shadowed.is_empty() {
    // APP_APPEARANCE__MODE overrides the saved choice; tell the user.
}
```

On first save, `~/.config/app/config.toml` does not exist, so the edit creates it with exactly
the two keys. Neither the shipped file nor any environment value is copied into it.

## Features

| Feature | Adds | Dependencies |
| --- | --- | --- |
| `write` | `WriteTarget`, `Source::write_target`, `File::writable`, `Files::writable`, `format::{Edit, Document, EditSet, Edits, Rewrite}`, `FileEdit`, `StagedEdit`, `WriteReport`, `WriteError`, the `Reloader` edit methods, and an `Edit` impl for each enabled built-in format | `toml_edit`, `jsonc-parser`, `yaml-edit` (open questions 2 and 3) |

- **Unconditional additions:** `FormatSet::id_by_extension` and `FormatSet::first_id`. A
  format set does not depend on `write`, and a required trait method can't appear with a feature
  without breaking third-party implementations. See [Migration](#migration).
- **No item is gated on `write` together with a format feature** at the API level. The `Edit`
  impls sit inside each format's module under `cfg(feature = "write")`, as described in
  [the static guarantee](#the-static-guarantee).
- **How the editor dependencies are pulled in is open question 2.** Cargo cannot enable a
  dependency only when two features are both on. The recommended shape is `write =
  ["dep:toml_edit", "dep:jsonc-parser", "dep:yaml-edit"]`, so only applications that write pay
  for editors. With this shape, a TOML-only application that writes also compiles the YAML and
  JSON editors.
- `just features` gains `write`. The README feature table and the `AGENTS.md` crate-boundaries
  bullet list it.

## Dependencies

Each needs the owner's sign-off by name. None is assumed approved.

| Crate | Version | Why | Gating | Adds to the tree | License |
| --- | --- | --- | --- | --- | --- |
| `toml_edit` | 0.25 | Preserving TOML editor: comments, order, table styles | optional, enabled by `write` | `toml_edit`, `indexmap`, `hashbrown`, `equivalent` (parser, writer and `winnow` are shared with `toml` 1.2) | MIT OR Apache-2.0 |
| `jsonc-parser` | 0.34, feature `cst` | Preserving JSON, sonic-rs JSON and JSON5 editor: one CST for all three | optional, enabled by `write` | itself only | MIT |
| `yaml-edit` | 0.3, `default-features = false` | Preserving YAML editor | optional, enabled by `write` | `rowan`, `countme`, `rustc-hash`, `text-size`, `hashbrown` 0.14 (duplicate-version warning) | Apache-2.0 |

RON needs no dependency under either option of question 4. `cargo deny check` must pass for each
approved crate; all of these licenses are already in `deny.toml`'s allow list.

## Migration

Nothing existing changes behaviour. With `write` off, the API is identical to today's, apart
from:

| Change | Who notices |
| --- | --- |
| `FormatSet` gains the required methods `id_by_extension` and `first_id` | A third-party type implementing `FormatSet` directly (not through `Format`, `Cons` or a tuple) must add them. Pre-release, so acceptable. |
| `Read` gains a private field (its write target) | Nobody: its fields are already private. |

Upwell (#14):

- `Cfg<T>`-level saving goes through `AppRuntime`'s `Reloader`. Its own async reload hooks run
  through its driver, so upwell's adapter uses `stage_edit(…)?.write()` and lets the driver
  publish, rather than `commit()`, which would bypass its hooks.

## Tests

- **Write targets.**
  - A writable `Files` search with no file targets `<base>.<first extension>`.
  - With two present files, the later one in merge order is the target.
  - An unmarked file is never a target.
  - A `ProfilePlan` root is a target and its profiles are not.
  - A reload that creates the user file moves the default target to it.
- **The static guarantee.**
  - The const assertion compiles under `just features` and with all features.
  - A `trybuild` UI test: a reloader over `Cons<NoEdit, Enabled>` has no `edit_file`, with the
    `on_unimplemented` note.
- **Per format** (fixtures with comments, unusual layout, and nested and inline tables):
  - setting an existing key, adding a key, adding a nested table, and removing a key change only
    those lines (snapshot of the text);
  - the result parses back to the expected tree.
  - TOML: inline tables, dotted keys, and arrays of tables left untouched.
  - YAML: block and flow mappings; an anchored mapping is `Shape`.
  - JSON5: unquoted keys and comments survive.
  - RON: named structs, anonymous structs and maps.
- **`FileEdit` checks.**
  - `NotATable` (`at` names the scalar).
  - `InvalidPath`.
  - `Secret`: a direct path, a path below a secret, a table containing one, a map `*` segment
    and a flattened field.
  - `Templated`, and `replace_templates` lifting it.
  - `Render`: a TOML null, an integer past `i64`, NaN in JSON.
  - A literal `${X}` string is written escaped and reads back literal.
- **The transaction.**
  - An edit updates a bound `Live<T>` before `edit_file` returns.
  - An edit that the bound type rejects returns `Rejected`, and the file is byte-for-byte
    unchanged.
  - A file changed between staging and commit returns `Conflict`.
  - A reload committed between staging and commit still ends with the edit published (`Stale`
    → reload).
  - An edit that changes nothing writes nothing (the modification time is unchanged).
  - Shadowing: with `APP_APPEARANCE__MODE` set, the report lists `appearance.mode`.
  - `write_section` writes only changed leaves, and leaves an environment-derived value and an
    unchanged `${PORT}` alone.
- **The atomic write.**
  - No temporary file is left after a failure (an injected write error).
  - Permissions are kept (unix).
  - A symlinked target stays a symlink.
  - Missing parent directories are created.
- **With `NotifyWatcher`** (tempdir, generous timeout, no retries): one edit leads to exactly
  one driver reload attempt, and that attempt is an empty commit (the generation is unchanged).
- **Verification.** A deliberately broken test `Document` produces `Verify`, and nothing is
  written.

## Implementation

A stack of PRs on `release/stable-api`, registered with `gh stack`. Each builds and passes
`just check` on its own. The counts are production lines, excluding tests and docs, against the
~500–1000 guideline.

1. **`feat(sources): writable sources and write targets (#65)`**, about 450 lines.
   - Adds the `write` feature, `WriteTarget`, `Source::write_target`, `File::writable` and
     `Files::writable`, and the `ProfilePlan` root rule.
   - Adds `FormatSet::{id_by_extension, first_id}`.
   - The engine records candidates and supports read overrides; `Discovered` and `State` carry
     the candidates.
   - Adds `Reloader::{write_target, write_targets}`.
2. **`feat(format): Edit, EditSet and FileEdit (#65)`**, about 900 lines.
   - Adds `format::edit` with `Edit`, `Document`, `EditSet` (including tuples), `Edits` and
     `Rewrite`.
   - Adds `FileEdit` with its checks, the `to_value` serializer, the secret-path walk, and
     `WriteError`.
   - Every built-in format implements `Edit` with `Rewrite<Self>`, so the static guarantee holds
     from this PR on, and no format is ever "unsupported", even mid-stack.
   - Adds the const assertion.
3. **`feat(reload): edit and write back through the reloader (#65)`**, about 700 lines.
   - Adds `stage_edit`, `StagedEdit`, `edit_file`, `edit_file_at`, `write_section` and
     `WriteReport`.
   - Adds verification, the edit lock, the content check, the atomic write, the `Stale`
     fallback and the shadowing report.
4. **`feat(format): preserve TOML, JSON, JSON5 and YAML on write (#65)`**, about 850 lines.
   - Switches `Toml`, `Json`, `SonicJson`, `Json5` and `Yaml` from `Rewrite` to
     `toml_edit`, `jsonc-parser` and `yaml-edit`.
   - Contains every new dependency, so the owner's dependency approval gates only this PR.
   - If a crate is rejected, its format keeps `Rewrite` until question 3 or 5 is settled.
5. **`feat(format): preserve RON on write (#65)`**, about 650 lines: the in-crate RON editor
   (question 4), replacing `Rewrite<Ron>`.

Docs (README feature table, `AGENTS.md`, crate docs on writing back) land with PR 3. No PR
edits `CHANGELOG.md`; release-plz generates it from the squash titles.

## New items

Every proposed public item, for review against the crate's naming:

| Item | Where | Gate |
| --- | --- | --- |
| `WriteTarget` | `aquifer::sources`, re-exported at the root | `write` |
| `Source::write_target` | `aquifer::sources::Source` | `write` |
| `File::writable`, `Files::writable` | `aquifer::sources` | `write` |
| `FormatSet::id_by_extension`, `FormatSet::first_id` | `aquifer::format` | none |
| `Edit`, `Document`, `EditSet`, `Edits`, `Rewrite` | `aquifer::format` (`Edit`, `EditSet` at the root) | `write` |
| `FileEdit`, `StagedEdit`, `WriteReport`, `WriteError`, `WriteErrorKind` | `aquifer::write`, re-exported at the root | `write` |
| `Reloader::{write_target, write_targets, edit_file, edit_file_at, stage_edit, write_section}` | `aquifer::Reloader` | `write` |

Crate-private: `value::to_value`, `Binding::describe`, the engine's candidate list and read
overrides, and the edit lock in the reloader's `Shared`.

## Open questions for the owner

Answered by the owner on 2026-12-05: questions 3, 4 and 9 (marked **Resolved**). The rest
keep their recommendations until answered.

1. **How is the target chosen?**
   - *Writable marks* (`File::writable`, `Files::writable`). The default is the topmost
     present one, else the first requested, which is created. `edit_file_at` picks another.
     Under `ProfilePlan`, only the root is writable.
   - *Inference:* the topmost file layer, with no marks. It can't create a file, and it writes
     into a shipped base file when the user file is missing.
   - *An explicit path on every call.*
   - Under `ProfilePlan`, profile files could also be writable (inheriting the root's mark).
   - **Recommendation:** writable marks, root only under `ProfilePlan`. Profiles can become
     opt-in later (`ProfilePlan::writable_profiles`) without a break.
2. **How do the editor dependencies get pulled in?**
   - *`write` enables every editor dependency.* Only writers pay. A writer also compiles the
     editors of formats it has turned off.
   - *Each format feature enables its own editor.* For example, `toml = ["dep:toml",
     "dep:toml_edit"]`. Then the default build (`toml`) compiles `toml_edit` for every
     application, writing or not.
   - *Replace the `toml` crate's parser with `toml_edit` for reading too.* This is no net new
     dependency for TOML, but it is a parser swap with its own regression risk (datetimes,
     error messages), and only TOML has an editor that can also read.
   - **Recommendation:** `write` enables every editor dependency. The cost lands only on
     applications that opt in, and the rule "features only add API" holds trivially.
3. **Do you approve the three dependencies?** `toml_edit` 0.25, `jsonc-parser` 0.34 with
   `cst`, and `yaml-edit` 0.3 without default features (table under
   [Dependencies](#dependencies)).
   - **Recommendation:** approve all three. A rejected one leaves its format on `Rewrite`
     (PR 4) until an alternative is chosen.
   - **Resolved:** all three approved.
4. **RON has no preserving editor crate. What should aquifer do?**
   - *An in-crate span-preserving editor* (about 650 lines, no dependency, verified on every
     write).
   - *`Rewrite<Ron>` for good.* It keeps the file's keys but drops comments and layout, and
     rewrites struct syntax `Name(field: …)` as map syntax `{"field": …}`. That is correct
     data, but an unpleasant diff for a hand-written RON file.
   - *Wait for `ron-edit`.* It is WIP and has no editing API.
   - **Recommendation:** the in-crate editor, in PR 5, with `Rewrite<Ron>` as the stopgap
     from PR 2 on.
   - **Resolved:** the owner accepted either the in-crate editor or no write-back for RON,
     leaving the bounds to say so. The in-crate editor is chosen: a built-in format without
     `Edit` would make an all-formats `Enabled` lose its edit API when `ron` is enabled, so a
     feature would remove API. The relaxed rule applies to user-defined formats instead (see
     question 10).
5. **YAML: `yaml-edit` or a fallback?**
   - *`yaml-edit`.* It preserves, but is pre-1.0 with one maintainer; verification and `Shape`
     contain the risk.
   - *`Rewrite<Yaml>`.* No dependency; it loses comments.
   - *An in-crate YAML editor.* YAML's grammar makes that a large, risky project.
   - **Recommendation:** `yaml-edit`, re-evaluated if it stalls. `Rewrite` remains the
     fallback without an API change.
6. **JSON family: `jsonc-parser` or an in-crate editor shared with RON?**
   - The RON editor's lexer and splicer could cover JSON and JSON5 with a format-specific
     lexer, at about 250 more lines and no dependency.
   - **Recommendation:** `jsonc-parser` now, since it is proven and has no dependencies.
     Revisit if the RON editor proves solid.
7. **Writing over a `${…}` template in the file.**
   - *Refuse* (`Templated`) unless the edit calls `replace_templates()`.
   - *Replace silently.*
   - **Recommendation:** refuse by default. Silently cutting an operator's environment
     override is the worse failure.
8. **Should `ConfigManager` also get `edit_file`?**
   - *`Reloader` only.*
   - *Also `ConfigManager::edit_file(&mut self)`,* which writes and re-runs the plan in place,
     with no bindings to validate and no generation.
   - **Recommendation:** `Reloader` only in this stack. A manager-only application can wrap
     its manager in a `Reloader` at no cost; add the manager form later if a user asks.
9. **Validate before writing, or write and then reload?** The issue says "an invalid edit is
   rejected the same way a hand edit is".
   - Validating first rejects it through the same staging, but leaves the file untouched.
   - Writing first leaves a file that fails the next start.
   - **Recommendation:** validate before writing.
   - **Resolved:** validate before writing.
10. **Is write-back required of user-defined formats?**
    - *Opt-in* (`Edit` separate from `Format`, as `Render` is). A set with a non-editing
      format has no edit API, which is a compile error, not a runtime "unsupported".
    - *Required* (`Edit` folded into `Format`). This breaks every third-party format and
      forces one to write before it can be read.
    - **Recommendation:** opt-in. Built-in formats always implement `Edit` under `write`, and
      the const assertion guarantees `Enabled: EditSet`. This matches the owner's relaxed rule
      (decision 1): a format that can't write back is fine, and its set simply has no edit
      API.
11. **Should `Conflict` be retried automatically?**
    - *Return it.* The closure runs once.
    - *Re-run the closure on the new text,* up to a bound.
    - **Recommendation:** return it. `edit_file` takes an `FnOnce`, and the caller knows
      whether its edit still makes sense on the new text.
12. **Secrets known only through `#[derive(Config)]`.** A hand-written `ConfigProperties`
    type's `Secret<T>` fields are invisible to tracing.
    - **Recommendation:** accept the limit and document it on `edit_file`. Making `Secret<T>`
      visible to tracing would change how it deserializes in RON.
