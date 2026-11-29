//! `#[config(default = "..")]` field templates and the `#[config(default)]` variant marker,
//! lowered to the `DefaultSpec` constant.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Fields, LitStr};

use super::attrs::{field_default, variant_is_default};
use super::serde_attrs::{
    field_serde_name, serde_flag, serde_rename_all, serde_string_arg, variant_serde_name,
};
use crate::case::RenameRule;
use crate::root::Root;

/// The `const DEFAULTS: DefaultSpec = ..` item, or nothing when the type declares no default
/// (so the trait's `DefaultSpec::None` stands).
///
/// Every value is a string literal, so the spec is built from `&'static` slices with no
/// runtime allocation. A struct yields `DefaultSpec::Fields`; an enum yields
/// `DefaultSpec::Variants`, listing only variants with at least one defaulted field.
pub(super) fn build_defaults(item: &DeriveInput, root: &Root) -> syn::Result<TokenStream> {
    let rename_all = serde_rename_all(&item.attrs, "rename_all")?;

    match &item.data {
        Data::Struct(data) => {
            let fields = field_defaults(&data.fields, rename_all)?;

            if fields.is_empty() {
                return Ok(quote!());
            }

            let default_spec = root.path("DefaultSpec");
            let entries = entries(&fields);

            Ok(quote! {
                const DEFAULTS: #default_spec = #default_spec::Fields(&[ #(#entries),* ]);
            })
        }

        Data::Enum(data) => enum_defaults(item, data.variants.iter(), rename_all, root),

        Data::Union(data) => Err(syn::Error::new_spanned(
            data.union_token,
            "`Config` cannot be derived for a union",
        )),
    }
}

fn enum_defaults<'a>(
    item: &DeriveInput,
    variants: impl Iterator<Item = &'a syn::Variant>,
    rename_all: Option<RenameRule>,
    root: &Root,
) -> syn::Result<TokenStream> {
    let rename_all_fields = serde_rename_all(&item.attrs, "rename_all_fields")?;
    let mut defaulted = Vec::new();
    let mut default_variant: Option<(String, bool)> = None;

    for variant in variants {
        let key = variant_serde_name(variant, rename_all)?;
        let rule = serde_rename_all(&variant.attrs, "rename_all")?.or(rename_all_fields);
        let fields = field_defaults(&variant.fields, rule)?;

        if variant_is_default(&variant.attrs)? {
            if default_variant.is_some() {
                return Err(syn::Error::new_spanned(
                    &variant.ident,
                    "only one variant may be marked `#[config(default)]`",
                ));
            }

            default_variant = Some((key.clone(), matches!(variant.fields, Fields::Unit)));
        }

        if !fields.is_empty() {
            defaulted.push((key, fields));
        }
    }

    if default_variant.is_none() && defaulted.is_empty() {
        return Ok(quote!());
    }

    let default_spec = root.path("DefaultSpec");
    let tagging = enum_tag_tokens(&item.attrs, root)?;
    let default = match &default_variant {
        Some((tag, is_unit)) => quote!(::core::option::Option::Some((#tag, #is_unit))),
        None => quote!(::core::option::Option::None),
    };
    let variants = defaulted.iter().map(|(variant, fields)| {
        let entries = entries(fields);

        quote!((#variant, &[ #(#entries),* ]))
    });

    Ok(quote! {
        const DEFAULTS: #default_spec = #default_spec::Variants {
            tagging: #tagging,
            default: #default,
            fields: &[ #(#variants),* ],
        };
    })
}

fn entries(fields: &[(String, LitStr)]) -> impl Iterator<Item = TokenStream> + '_ {
    fields.iter().map(|(field, lit)| quote!((#field, #lit)))
}

/// The `(serde field name, template)` pairs of the defaulted named fields in `fields`.
///
/// The key is the name serde *deserializes* into (a field's `#[serde(rename = "..")]`, else
/// `rule` applied to the identifier), so the default lands under the same key as the file
/// value. A default on an unnamed (tuple) field is rejected: there is no name to key it by.
fn field_defaults(fields: &Fields, rule: Option<RenameRule>) -> syn::Result<Vec<(String, LitStr)>> {
    let mut defaults = Vec::new();

    for field in fields {
        let Some(template) = field_default(&field.attrs)? else {
            continue;
        };
        let Some(ident) = &field.ident else {
            return Err(syn::Error::new_spanned(
                template,
                "`#[config(default = \"..\")]` is only supported on named fields",
            ));
        };

        defaults.push((
            field_serde_name(&field.attrs, &ident.to_string(), rule)?,
            template,
        ));
    }

    Ok(defaults)
}

/// The `EnumTag` describing the enum's serde representation, so the merge can synthesize a
/// default variant in the shape serde deserializes: `#[serde(untagged)]`,
/// `#[serde(tag = "..")]`, `#[serde(tag = "..", content = "..")]`, or external.
pub(super) fn enum_tag_tokens(attrs: &[Attribute], root: &Root) -> syn::Result<TokenStream> {
    let enum_tag = root.path("EnumTag");

    if serde_flag(attrs, "untagged")? {
        return Ok(quote!(#enum_tag::Untagged));
    }

    let tokens = match (
        serde_string_arg(attrs, "tag")?,
        serde_string_arg(attrs, "content")?,
    ) {
        (Some(tag), Some(content)) => quote!(#enum_tag::Adjacent { tag: #tag, content: #content }),
        (Some(tag), None) => quote!(#enum_tag::Internal { tag: #tag }),
        _ => quote!(#enum_tag::External),
    };

    Ok(tokens)
}
