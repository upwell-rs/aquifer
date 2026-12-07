//! `#[derive(Config)]`: implements `Config` (`NAME`, `DEFAULTS`, `SCHEMA`) and
//! `DescribedValue` for a struct or enum, plus `ConfigPath` when the type declares a path and
//! `Codec`, through serde, unless the type declares `codec = manual`. Under aquifer's
//! `serde-blanket` feature, forwarded to this crate, it emits no `Codec`, which aquifer's
//! blanket impl provides, and rejects `codec = manual`. With `validate`, it also expands
//! vetter's rules and overrides `Config::validate`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Ident, LitStr};

use attrs::ContainerArgs;

use crate::root::Root;

mod attrs;
mod defaults;
mod schema;
mod serde_attrs;
mod validate;

pub(crate) fn expand(item: &DeriveInput) -> syn::Result<TokenStream> {
    reject_generics(item)?;

    let args = ContainerArgs::parse(&item.attrs)?;
    let root = Root::new(args.krate);
    let ident = &item.ident;
    let name = args
        .name
        .unwrap_or_else(|| LitStr::new(&ident.to_string(), ident.span()));
    let config = root.path("Config");
    let serde_codec = match args.manual_codec {
        Some(manual) if cfg!(feature = "serde-blanket") => {
            return Err(manual_under_blanket(&manual));
        }
        Some(_) => false,
        None => true,
    };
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

    let (validate_hook, validate_rules) = match &args.validate {
        Some(flag) => validate::expand_validate(item, &root, flag)?,
        None => (TokenStream::new(), TokenStream::new()),
    };
    let undeclared_schema = serde_codec.then(|| undeclared_schema(&root));
    let codec =
        (serde_codec && !cfg!(feature = "serde-blanket")).then(|| serde_codec_impl(ident, &root));

    Ok(quote! {
        #[automatically_derived]
        impl #config for #ident {
            const NAME: &'static str = #name;

            #defaults

            #schema

            #undeclared_schema

            #validate_hook
        }

        #codec

        #validate_rules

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

/// The error for `codec = manual` under aquifer's `serde-blanket` feature, where aquifer's
/// blanket impl is the `Codec` of every `Deserialize` type.
fn manual_under_blanket(manual: &Ident) -> syn::Error {
    syn::Error::new_spanned(
        manual,
        "`codec = manual` is not available with aquifer's `serde-blanket` feature, which a crate \
         in this build enables: every `Deserialize` type is then a `Codec` through serde. Remove \
         `codec = manual` to read this type through serde; a type that is not `Deserialize` \
         needs a hand-written `Config` beside its `Codec`",
    )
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
