//! `#[config(validate)]`: vetter's `#[validate(..)]` rules, expanded through
//! `vetter-macros-core` with vetter named under aquifer's `__private`, and the
//! `Config::validate` hook that runs them. Without aquifer's `validate` feature the flag is an
//! error on the flag itself.

use proc_macro2::TokenStream;
use syn::{DeriveInput, Path};

use crate::root::Root;

/// The `Config::validate` override and vetter's expansion for `item`.
#[cfg(feature = "validate")]
pub(super) fn expand_validate(
    item: &DeriveInput,
    root: &Root,
    _flag: &Path,
) -> syn::Result<(TokenStream, TokenStream)> {
    let rules = vetter_macros_core::expand_validate(&vetter_input(item, root))?;

    Ok((hook(root), rules))
}

/// The flag without aquifer's `validate` feature: an error spanned on `validate`.
#[cfg(not(feature = "validate"))]
pub(super) fn expand_validate(
    _item: &DeriveInput,
    _root: &Root,
    flag: &Path,
) -> syn::Result<(TokenStream, TokenStream)> {
    Err(syn::Error::new_spanned(
        flag,
        "`#[config(validate)]` needs aquifer's `validate` feature",
    ))
}

/// `item` with `#[validate(crate = <root>::__private::vetter, no_async)]` appended, so vetter's
/// output names vetter through aquifer and leaves out the async impl aquifer never calls.
#[cfg(feature = "validate")]
fn vetter_input(item: &DeriveInput, root: &Root) -> DeriveInput {
    let vetter = root.path("__private::vetter");
    let mut input = item.clone();

    input
        .attrs
        .push(syn::parse_quote!(#[validate(crate = #vetter, no_async)]));

    input
}

/// `Config::validate` as vetter's collected checks, converted to aquifer's `Invalid`.
#[cfg(feature = "validate")]
fn hook(root: &Root) -> TokenStream {
    let invalid = root.path("Invalid");
    let validate_ext = root.path("__private::vetter::ValidateExt");
    let invalid_from_vetter = root.path("__private::invalid_from_vetter");

    quote::quote! {
        fn validate(&self) -> ::core::result::Result<(), #invalid> {
            #validate_ext::validate_all(self).map_err(#invalid_from_vetter)
        }
    }
}

#[cfg(test)]
mod tests;
