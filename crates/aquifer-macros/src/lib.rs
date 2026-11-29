//! The `#[derive(Config)]` macro for [aquifer](https://docs.rs/aquifer). Depend on `aquifer`
//! and use it as `aquifer::Config`; this crate is its implementation.

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod case;
mod config;
mod location;
mod root;

/// Derives `ConfigProperties` for a struct or enum that also derives `serde::Deserialize`,
/// with its full static schema (fields, serde names, types, docs, defaults and declaration
/// positions) as constants, so tooling can describe the type without running it.
///
/// `#[config(..)]` is the only helper attribute:
///
/// - on the type: `name = ".."` (the display name; defaults to the type's name),
///   `path = ".."` (implements `ConfigPath`, so the type works with `get_declared` and the
///   other `*_declared` APIs), and `crate = path` (where aquifer is, for a crate that
///   re-exports it; defaults to `::aquifer`);
/// - on a named field: `default = ".."`, a template merged under the config, resolved through
///   the usual `${..}` placeholders;
/// - on an enum variant: `default`, the variant used when the config names none.
///
/// serde's `rename`, `rename_all`, `rename_all_fields`, `skip`, `skip_deserializing`,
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
