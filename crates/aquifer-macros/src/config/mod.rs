//! `#[derive(Config)]`: implements `Config` (`NAME`, `DEFAULTS`, `SCHEMA`) and
//! `DescribedValue` for a struct or enum, plus `ConfigPath` when the type declares a path and
//! `Codec`, through serde, unless the type declares `codec = manual`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Ident, LitStr};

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
    let config = root.path("Config");
    let serde_codec = args.manual_codec.is_none();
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

    let undeclared_schema = serde_codec.then(|| undeclared_schema(&root));
    let codec = serde_codec.then(|| serde_codec_impl(ident, &root));

    Ok(quote! {
        #[automatically_derived]
        impl #config for #ident {
            const NAME: &'static str = #name;

            #defaults

            #schema

            #undeclared_schema
        }

        #codec

        #described_value

        #config_path
    })
}

/// The `Codec` impl that reads the type through its serde `Deserialize` impl.
fn serde_codec_impl(ident: &Ident, root: &Root) -> TokenStream {
    let codec = root.path("Codec");
    let resolve = root.path("Resolve");
    let config_reader = root.path("ConfigReader");
    let template_error = root.path("TemplateError");

    quote! {
        #[automatically_derived]
        impl #codec for #ident {
            fn decode<R: #resolve>(
                reader: #config_reader<'_, '_, R>,
            ) -> ::core::result::Result<Self, #template_error> {
                reader.serde()
            }
        }
    }
}

/// `Config::undeclared_schema` as the type's traced `Deserialize` shape.
fn undeclared_schema(root: &Root) -> TokenStream {
    let value_schema = root.path("schema::ValueSchema");
    let trace = root.path("schema::trace");

    quote! {
        fn undeclared_schema() -> #value_schema {
            #trace::<Self>()
        }
    }
}

/// Rejects a generic type: `Config` needs a `'static`, `Send + Sync` type that is a `Codec`
/// (through serde, `DeserializeOwned`), which an impl over arbitrary parameters cannot promise.
fn reject_generics(item: &DeriveInput) -> syn::Result<()> {
    if item.generics.params.is_empty() && item.generics.where_clause.is_none() {
        return Ok(());
    }

    Err(syn::Error::new_spanned(
        &item.generics,
        "`Config` cannot be derived for a generic type",
    ))
}
