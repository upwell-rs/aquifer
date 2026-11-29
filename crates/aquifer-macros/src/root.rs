//! The crate path every generated item is reached through.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Path, parse_quote};

/// The path of the `aquifer` crate as the deriving crate sees it: `::aquifer`, or the
/// `#[config(crate = ..)]` override for a crate that re-exports aquifer.
pub(crate) struct Root(Path);

impl Root {
    pub(crate) fn new(krate: Option<Path>) -> Self {
        Self(krate.unwrap_or_else(|| parse_quote!(::aquifer)))
    }

    /// The absolute path of `item` (such as `schema::ConfigSchema`) under the root.
    pub(crate) fn path(&self, item: &str) -> TokenStream {
        let root = &self.0;
        let item: Path = syn::parse_str(item).expect("generated item paths are valid paths");

        quote!(#root::#item)
    }
}
