//! The `#[derive(Config)]` and `defaults!` macros for [aquifer](https://docs.rs/aquifer).
//! Depend on `aquifer` and use them as `aquifer::Config` and `aquifer::defaults!` (behind its
//! `embed` feature); this crate is their implementation.

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod case;
mod config;
#[cfg(feature = "embed")]
mod defaults;
mod location;
mod root;

/// Derives `Config` for a struct or enum that also derives `serde::Deserialize`,
/// with its full static schema (fields, serde names, types, docs, defaults and declaration
/// positions) as constants, so tooling can describe the type without running it. It also
/// implements `Codec`, reading the type through its `Deserialize` impl, unless the type
/// declares `codec = manual`. With aquifer's `serde-blanket` feature it implements no `Codec`
/// (aquifer's blanket impl reads every `Deserialize` type), and `codec = manual` is an error.
///
/// `#[config(..)]` is the derive's own helper attribute:
///
/// - on the type: `name = ".."` (the display name; defaults to the type's name),
///   `path = ".."` (implements `ConfigPath`, so the type works with `get_declared` and the
///   other `*_declared` APIs), `crate = path` (where aquifer is, for a crate that
///   re-exports it; defaults to `::aquifer`), `codec = manual` (no `Codec` impl: you
///   write it, for a type serde cannot read; the schema and defaults are derived as usual),
///   and `validate` (see below);
/// - on a named field: `default = ".."`, a template merged under the config, resolved through
///   the usual `${..}` placeholders;
/// - on a named field: `nested`, for a field holding another config section (a
///   `Config` type, bare or in `Arc`, `Box` or `Option`), so the section's own
///   defaults are filled into its table when the parent is bound;
/// - on an enum variant: `default`, the variant used when the config names none.
///
/// A `nested` section whose table is absent is created and filled, so its defaults apply even
/// when the config never mentions it. Through an `Option` the field stays `None` instead: a
/// present table is filled, an absent one is left absent. The section's defaults land at its
/// real path, so its templates resolve as they do when it is bound on its own. `nested` works
/// on the named fields of enum variants too, and cannot be combined with `default = ".."`,
/// `#[serde(flatten)]` or `#[serde(skip)]`. It is opt-in because a derive cannot tell whether
/// a field's type is a config section. A section cannot nest its own type, even through an
/// `Option`: its defaults would never end, so the compiler reports a cycle. A nested field is
/// never required in the schema. The `aquifer` crate docs show an example.
///
/// serde's `rename`, `rename_all`, `rename_all_fields`, `alias`, `skip`, `skip_deserializing`,
/// `default`, `flatten`, `transparent`, `tag`, `content` and `untagged` are read, so the
/// schema and the defaults use the names serde deserializes. Generic types and unions are
/// rejected.
///
/// `#[config(validate)]`, with aquifer's `validate` feature, also expands
/// [vetter](https://docs.rs/vetter)'s rules, written as vetter documents them in
/// `#[validate(..)]` attributes on the fields and the type, and overrides `Config::validate`
/// to run them all, so every typed read and reload staging checks the value. It works on
/// structs only. A `#[validate(nested)]` field's type needs `#[config(validate)]` too, and the
/// type must not also derive vetter's `Validate`. Without `#[config(validate)]`, the
/// `#[validate(..)]` attributes do nothing; without the feature, the flag is a compile error.
#[proc_macro_derive(Config, attributes(config, validate))]
pub fn derive_config(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as DeriveInput);

    config::expand(&item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Reads, parses and checks a base config file at compile time, as an `aquifer::Defaults` that
/// is usable in a `static`: `defaults!("config/defaults.toml")`.
///
/// The path is relative to the invoking crate's `CARGO_MANIFEST_DIR`. The format is chosen by
/// the file's extension among the formats compiled in, `.json` going to `SonicJson` ahead of
/// `Json` as at runtime, or named with `format = Toml` (or `Yaml`, `Json`, `Json5`, `Ron`,
/// `SonicJson`). `crate = path` names where aquifer is, for a crate that re-exports it.
///
/// A missing file, a syntax error (with its line and column), a malformed `${..}` placeholder
/// (with its dotted key), a top level that is not a table, and an extension or format whose
/// feature is off are compile errors on the path. None of them quotes the file's text. Editing
/// the file rebuilds the crate.
#[cfg(feature = "embed")]
#[proc_macro]
pub fn defaults(input: TokenStream) -> TokenStream {
    let args = parse_macro_input!(input as defaults::DefaultsArgs);
    let Some(manifest_dir) = std::env::var_os("CARGO_MANIFEST_DIR") else {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "`defaults!` needs CARGO_MANIFEST_DIR, which cargo sets",
        )
        .into_compile_error()
        .into();
    };

    defaults::expand(args, std::path::Path::new(&manifest_dir))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
