//! Declaration positions of the deriving type and its members.
//!
//! The emitted `file!()`/`line!()`/`column!()` carry the user token's span, so the compiler
//! resolves them at that token rather than at the derive.

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

use crate::root::Root;

/// A `SourceLocation` expression for the position of `span`.
pub(crate) fn source_location(span: Span, root: &Root) -> TokenStream {
    let location = root.path("schema::SourceLocation");

    quote_spanned!(span=> #location::new(::core::file!(), ::core::line!(), ::core::column!()))
}

/// An `ItemLocation` expression for the item named `item` whose identifier sits at `span`.
pub(crate) fn item_location(span: Span, item: &str, root: &Root) -> TokenStream {
    let item_location = root.path("schema::ItemLocation");
    let location = source_location(span, root);

    quote_spanned!(span=> #item_location::new(#location, ::core::module_path!(), #item))
}
