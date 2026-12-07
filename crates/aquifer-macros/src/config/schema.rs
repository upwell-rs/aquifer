//! The `ConfigSchema` constant: a config type's fields, variants, docs, defaults, and
//! declaration positions, for tooling.
//!
//! It reads the same serde attributes and `#[config(default = "..")]` templates as the
//! defaults, so it reports exactly the names and defaults the type deserializes with. A
//! `#[config(nested)]` field has no template of its own and is not required, since its section
//! is created from the section type's defaults; its value schema describes those.

use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::{Attribute, Data, DeriveInput, Expr, ExprLit, Field, Fields, Lit, Meta, Type, Variant};

use super::attrs::{FieldArgs, variant_is_default};
use super::serde_attrs::{
    field_serde_name, serde_aliases, serde_flag, serde_rename_all, variant_serde_name,
};
use crate::case::RenameRule;
use crate::root::Root;

/// The `const SCHEMA: ConfigSchema = ..` item for the `Config` impl.
pub(super) fn build_schema(item: &DeriveInput, root: &Root) -> syn::Result<TokenStream> {
    let schema = root.path("schema::ConfigSchema");
    let docs = doc_text(&item.attrs);
    let source = crate::location::item_location(item.ident.span(), &item.ident.to_string(), root);
    let container_default = serde_flag(&item.attrs, "default")?;
    let shape = match &item.data {
        Data::Struct(data) => struct_shape(item, &data.fields, container_default, root)?,

        Data::Enum(data) => enum_shape(item, data.variants.iter(), root)?,

        Data::Union(data) => {
            return Err(syn::Error::new_spanned(
                data.union_token,
                "`Config` cannot be derived for a union",
            ));
        }
    };

    Ok(quote! {
        const SCHEMA: #schema = #schema {
            docs: #docs,
            source: ::core::option::Option::Some(#source),
            shape: #shape,
        };
    })
}

/// The `DescribedValue` impl that lets a field of this type carry its declared schema.
pub(super) fn described_value_impl(item: &DeriveInput, root: &Root) -> TokenStream {
    let ident = &item.ident;
    let described_value = root.path("schema::DescribedValue");
    let value_schema = root.path("schema::ValueSchema");
    let config_value_schema = root.path("schema::config_value_schema");

    quote! {
        impl #described_value for #ident {
            fn describe() -> #value_schema {
                #config_value_schema::<Self>()
            }
        }
    }
}

/// A named struct's fields, or — for a transparent, newtype, or tuple struct — the value it
/// deserializes as.
fn struct_shape(
    item: &DeriveInput,
    fields: &Fields,
    container_default: bool,
    root: &Root,
) -> syn::Result<TokenStream> {
    let shape = root.path("schema::ConfigShape");
    let value_schema = root.path("schema::ValueSchema");
    let transparent = serde_flag(&item.attrs, "transparent")?;
    let values = fields
        .iter()
        .map(|field| value_probe(&field.ty, root))
        .collect::<Vec<_>>();

    let tokens = match fields {
        Fields::Named(_) if transparent && values.len() == 1 => {
            let value = &values[0];

            quote!(#shape::Value(#value))
        }

        Fields::Named(_) => {
            let rule = serde_rename_all(&item.attrs, "rename_all")?;
            let fields = field_schemas(fields, rule, container_default, root)?;

            quote!(#shape::Struct(&[ #(#fields),* ]))
        }

        Fields::Unnamed(_) if values.len() == 1 => {
            let value = &values[0];

            quote!(#shape::Value(#value))
        }

        Fields::Unnamed(_) => quote! {
            #shape::Value((|| #value_schema::Tuple(::std::vec![ #((#values)()),* ])) as fn() -> #value_schema)
        },

        Fields::Unit => quote!(#shape::Value((|| #value_schema::Unit) as fn() -> #value_schema)),
    };

    Ok(tokens)
}

fn enum_shape<'a>(
    item: &DeriveInput,
    variants: impl Iterator<Item = &'a Variant>,
    root: &Root,
) -> syn::Result<TokenStream> {
    let shape = root.path("schema::ConfigShape");
    let tagging = super::defaults::enum_tag_tokens(&item.attrs, root)?;
    let rename_all = serde_rename_all(&item.attrs, "rename_all")?;
    let rename_all_fields = serde_rename_all(&item.attrs, "rename_all_fields")?;
    let mut schemas = Vec::new();

    for variant in variants {
        if is_skipped(&variant.attrs)? {
            continue;
        }

        schemas.push(variant_schema(
            variant,
            rename_all,
            rename_all_fields,
            root,
        )?);
    }

    Ok(quote!(#shape::Enum { tagging: #tagging, variants: &[ #(#schemas),* ] }))
}

fn variant_schema(
    variant: &Variant,
    rename_all: Option<RenameRule>,
    rename_all_fields: Option<RenameRule>,
    root: &Root,
) -> syn::Result<TokenStream> {
    let variant_schema = root.path("schema::VariantSchema");
    let payload_ty = root.path("schema::VariantPayload");
    let name = variant_serde_name(variant, rename_all)?;
    let ident = variant.ident.to_string();
    let docs = doc_text(&variant.attrs);
    let default = variant_is_default(&variant.attrs)?;
    let source = crate::location::source_location(variant.ident.span(), root);
    let payload = match &variant.fields {
        Fields::Unit => quote!(#payload_ty::Unit),

        Fields::Named(_) => {
            let rule = serde_rename_all(&variant.attrs, "rename_all")?.or(rename_all_fields);
            let fields = field_schemas(&variant.fields, rule, false, root)?;

            quote!(#payload_ty::Struct(&[ #(#fields),* ]))
        }

        Fields::Unnamed(unnamed) => {
            let values = unnamed
                .unnamed
                .iter()
                .map(|field| value_probe(&field.ty, root));

            quote!(#payload_ty::Tuple(&[ #(#values),* ]))
        }
    };

    Ok(quote! {
        #variant_schema {
            name: #name,
            ident: #ident,
            docs: #docs,
            default: #default,
            source: #source,
            payload: #payload,
        }
    })
}

/// The `FieldSchema` literals of the named, deserialized fields in `fields`.
fn field_schemas(
    fields: &Fields,
    rule: Option<RenameRule>,
    container_default: bool,
    root: &Root,
) -> syn::Result<Vec<TokenStream>> {
    let Fields::Named(named) = fields else {
        return Ok(Vec::new());
    };
    let mut schemas = Vec::new();

    for field in &named.named {
        if is_skipped(&field.attrs)? {
            continue;
        }

        schemas.push(field_schema(field, rule, container_default, root)?);
    }

    Ok(schemas)
}

fn field_schema(
    field: &Field,
    rule: Option<RenameRule>,
    container_default: bool,
    root: &Root,
) -> syn::Result<TokenStream> {
    let field_schema = root.path("schema::FieldSchema");
    let ident = field.ident.as_ref().expect("named field has an identifier");
    let ident_text = ident.to_string();
    let name = field_serde_name(&field.attrs, &ident_text, rule)?;
    let aliases = serde_aliases(&field.attrs)?;
    let docs = doc_text(&field.attrs);
    let ty = &field.ty;
    let declared_type = type_text(ty);
    let FieldArgs { default, nested } = FieldArgs::parse(&field.attrs)?;
    let required = default.is_none()
        && nested.is_none()
        && !container_default
        && !serde_flag(&field.attrs, "default")?
        && !is_option(ty);
    let default = match default {
        Some(template) => quote!(::core::option::Option::Some(#template)),
        None => quote!(::core::option::Option::None),
    };
    let secret = names_secret(ty.to_token_stream());
    let flatten = serde_flag(&field.attrs, "flatten")?;
    let source = crate::location::source_location(ident.span(), root);
    let value = value_probe(ty, root);

    Ok(quote! {
        #field_schema {
            name: #name,
            aliases: &[ #(#aliases),* ],
            ident: #ident_text,
            docs: #docs,
            declared_type: #declared_type,
            rust_type: ::core::any::type_name::<#ty>,
            default: #default,
            required: #required,
            secret: #secret,
            flatten: #flatten,
            source: #source,
            value: #value,
        }
    })
}

/// A `fn() -> ValueSchema` describing `ty` at the richest available level: its declared
/// schema, its traced `Deserialize` shape, or an opaque value.
///
/// The `&&&` receiver selects the level by autoref ranking, which `needless_borrow` would
/// otherwise flag in the user's crate.
fn value_probe(ty: &Type, root: &Root) -> TokenStream {
    let probe = root.path("schema::__probe");
    let value_schema = root.path("schema::ValueSchema");

    quote! {
        (|| {
            use #probe::{ViaDescribed as _, ViaOpaque as _, ViaSerde as _};

            #[allow(clippy::needless_borrow)]
            let schema = (&&&#probe::Probe::<#ty>::NEW).value_schema();

            schema
        }) as fn() -> #value_schema
    }
}

/// Whether serde never deserializes the item (`skip` / `skip_deserializing`).
fn is_skipped(attrs: &[Attribute]) -> syn::Result<bool> {
    Ok(serde_flag(attrs, "skip")? || serde_flag(attrs, "skip_deserializing")?)
}

/// The item's `///` documentation, one line per doc attribute, common leading space removed.
fn doc_text(attrs: &[Attribute]) -> String {
    let lines = attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .filter_map(|attr| match &attr.meta {
            Meta::NameValue(meta) => match &meta.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(text),
                    ..
                }) => Some(text.value()),
                _ => None,
            },
            _ => None,
        })
        .collect::<Vec<_>>();
    let text = lines
        .iter()
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");

    text.trim().to_string()
}

/// Whether `ty` is written as an `Option<..>`, which serde treats as not required.
fn is_option(ty: &Type) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };

    path.path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "Option")
}

/// Whether a type names `Secret` anywhere, as in `Secret<String>`, `Option<Secret<String>>`
/// or `aquifer::Secret<u16>`. Syntactic, so an alias hides it and a type of your own called
/// `Secret` counts, which errs on the side of redacting.
fn names_secret(tokens: TokenStream) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Ident(ident) => ident == "Secret",
        TokenTree::Group(group) => names_secret(group.stream()),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}

/// `ty` as source-like text: `Option<Vec<String>>` rather than token-spaced output.
fn type_text(ty: &Type) -> String {
    let text = ty.to_token_stream().to_string();

    [
        (" :: ", "::"),
        (":: ", "::"),
        (" < ", "<"),
        ("< ", "<"),
        (" <", "<"),
        (" >", ">"),
        (" ,", ","),
        ("& ", "&"),
    ]
    .iter()
    .fold(text, |text, (from, to)| text.replace(from, to))
}

#[cfg(test)]
mod tests;
