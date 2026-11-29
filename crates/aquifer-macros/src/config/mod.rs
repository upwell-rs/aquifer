//! `#[derive(Config)]`: implements `ConfigProperties` (`NAME`, `DEFAULTS`, `SCHEMA`) and
//! `DescribedValue` for a struct or enum, plus `ConfigPath` when the type declares a path.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, LitStr};

use attrs::ContainerArgs;

use crate::root::Root;

mod attrs;
mod defaults;
mod schema;
mod serde_attrs;

pub(crate) fn expand(item: &DeriveInput) -> syn::Result<TokenStream> {
    reject_generics(item)?;

    let args = ContainerArgs::parse(&item.attrs)?;
    let root = Root::new(args.krate);
    let ident = &item.ident;
    let name = args
        .name
        .unwrap_or_else(|| LitStr::new(&ident.to_string(), ident.span()));
    let config_properties = root.path("ConfigProperties");
    let schema = schema::build_schema(item, &root)?;
    let defaults = defaults::build_defaults(item, &root)?;
    let described_value = schema::described_value_impl(item, &root);
    let config_path = args.path.map(|path| {
        let config_path = root.path("ConfigPath");

        quote! {
            #[automatically_derived]
            impl #config_path for #ident {
                const PATH: &'static str = #path;
            }
        }
    });

    Ok(quote! {
        #[automatically_derived]
        impl #config_properties for #ident {
            const NAME: &'static str = #name;

            #defaults

            #schema
        }

        #described_value

        #config_path
    })
}

/// Rejects a generic type: `ConfigProperties` needs a `'static`, `DeserializeOwned`,
/// `Send + Sync` type, which an impl over arbitrary parameters cannot promise.
fn reject_generics(item: &DeriveInput) -> syn::Result<()> {
    if item.generics.params.is_empty() && item.generics.where_clause.is_none() {
        return Ok(());
    }

    Err(syn::Error::new_spanned(
        &item.generics,
        "`Config` cannot be derived for a generic type",
    ))
}
