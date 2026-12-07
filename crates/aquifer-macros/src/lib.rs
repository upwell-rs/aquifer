//! The `#[derive(Config)]` macro for [aquifer](https://docs.rs/aquifer). Depend on `aquifer`
//! and use it as `aquifer::Config`; this crate is its implementation.

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod case;
mod config;
mod location;
mod root;

/// Derives `Config` for a struct or enum that also derives `serde::Deserialize`,
/// with its full static schema (fields, serde names, types, docs, defaults and declaration
/// positions) as constants, so tooling can describe the type without running it. It also
/// implements `Codec`, reading the type through its `Deserialize` impl, unless the type
/// declares `codec = manual`. With aquifer's `serde-blanket` feature it implements no `Codec`
/// (aquifer's blanket impl reads every `Deserialize` type), and `codec = manual` is an error.
///
/// `#[config(..)]` is the only helper attribute:
///
/// - on the type: `name = ".."` (the display name; defaults to the type's name),
///   `path = ".."` (implements `ConfigPath`, so the type works with `get_declared` and the
///   other `*_declared` APIs), `crate = path` (where aquifer is, for a crate that
///   re-exports it; defaults to `::aquifer`), and `codec = manual` (no `Codec` impl: you
///   write it, for a type serde cannot read; the schema and defaults are derived as usual);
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
#[proc_macro_derive(Config, attributes(config))]
pub fn derive_config(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as DeriveInput);

    config::expand(&item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
