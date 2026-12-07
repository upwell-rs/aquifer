//! The `#[config(..)]` helper attribute, read per position: the container, a field, a variant.
//!
//! Every position rejects a key it does not accept, naming the keys it does, so the attribute
//! can grow new keys without an old one silently doing nothing in the wrong place.

use syn::meta::ParseNestedMeta;
use syn::{Attribute, Ident, LitStr, Path};

/// The container's `#[config(name = "..", path = "..", crate = path, codec = manual, validate)]`
/// keys.
#[derive(Default)]
pub(super) struct ContainerArgs {
    pub(super) name: Option<LitStr>,
    pub(super) path: Option<LitStr>,
    pub(super) krate: Option<Path>,
    /// `codec = manual`: the author implements `Codec`, so the derive does not.
    pub(super) manual_codec: Option<Ident>,
    /// `validate`: the derive expands vetter's `#[validate(..)]` rules and fills
    /// `Config::validate` with them. The path spans the flag.
    pub(super) validate: Option<Path>,
}

impl ContainerArgs {
    pub(super) fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut args = Self::default();

        for_each_key(attrs, |meta| {
            if meta.path.is_ident("name") {
                set_once(&meta, &mut args.name, meta.value()?.parse()?)
            } else if meta.path.is_ident("path") {
                set_once(&meta, &mut args.path, meta.value()?.parse()?)
            } else if meta.path.is_ident("crate") {
                set_once(&meta, &mut args.krate, meta.value()?.parse()?)
            } else if meta.path.is_ident("codec") {
                let manual = parse_codec(&meta)?;

                set_once(&meta, &mut args.manual_codec, manual)
            } else if meta.path.is_ident("validate") {
                if !meta.input.is_empty() && !meta.input.peek(syn::Token![,]) {
                    return Err(meta
                        .error("`validate` takes no value; write the rules as `#[validate(..)]`"));
                }

                set_once(&meta, &mut args.validate, meta.path.clone())
            } else {
                Err(unknown_key(
                    &meta,
                    "type",
                    "`name`, `path`, `crate`, `codec` or `validate`",
                ))
            }
        })?;

        Ok(args)
    }
}

/// The value of `codec = ..`, which only `manual` is.
fn parse_codec(meta: &ParseNestedMeta) -> syn::Result<Ident> {
    let ident: Ident = meta.value()?.parse()?;

    if ident != "manual" {
        return Err(syn::Error::new_spanned(
            &ident,
            "expected `codec = manual`, which leaves the `Codec` impl to you",
        ));
    }

    Ok(ident)
}

/// A field's `#[config(default = "..")]` template or `#[config(nested)]` marker.
#[derive(Default)]
pub(super) struct FieldArgs {
    pub(super) default: Option<LitStr>,
    pub(super) nested: Option<Ident>,
}

impl FieldArgs {
    /// Reads a field's keys, rejecting `nested` together with `default`: a section's defaults
    /// come from its own type.
    pub(super) fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut args = Self::default();

        for_each_key(attrs, |meta| {
            if meta.path.is_ident("default") {
                let Ok(value) = meta.value() else {
                    return Err(meta.error(
                        "a field's `default` takes a template, e.g. `#[config(default = \"8080\")]`",
                    ));
                };

                set_once(&meta, &mut args.default, value.parse()?)
            } else if meta.path.is_ident("nested") {
                if !meta.input.is_empty() && !meta.input.peek(syn::Token![,]) {
                    return Err(meta.error("`nested` takes no value"));
                }

                let ident = meta.path.require_ident()?.clone();

                set_once(&meta, &mut args.nested, ident)
            } else {
                Err(unknown_key(
                    &meta,
                    "field",
                    "`default = \"..\"` or `nested`",
                ))
            }
        })?;

        if let (Some(_), Some(nested)) = (&args.default, &args.nested) {
            return Err(syn::Error::new_spanned(
                nested,
                "a field cannot be both `nested` and `default = \"..\"`; \
                 a nested section takes its defaults from its own type",
            ));
        }

        Ok(args)
    }
}

/// Whether a variant carries `#[config(default)]`, selecting it when the config names none.
pub(super) fn variant_is_default(attrs: &[Attribute]) -> syn::Result<bool> {
    let mut default = None;

    for_each_key(attrs, |meta| {
        if !meta.path.is_ident("default") {
            return Err(unknown_key(&meta, "variant", "`default`"));
        }

        if !meta.input.is_empty() && !meta.input.peek(syn::Token![,]) {
            return Err(meta
                .error("a variant's `default` takes no value; `default = \"..\"` is for fields"));
        }

        set_once(&meta, &mut default, ())
    })?;

    Ok(default.is_some())
}

/// Calls `visit` with every key of every `#[config(..)]` attribute in `attrs`.
fn for_each_key(
    attrs: &[Attribute],
    mut visit: impl FnMut(ParseNestedMeta) -> syn::Result<()>,
) -> syn::Result<()> {
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("config")) {
        attr.parse_nested_meta(&mut visit)?;
    }

    Ok(())
}

fn set_once<T>(meta: &ParseNestedMeta, slot: &mut Option<T>, value: T) -> syn::Result<()> {
    if slot.is_some() {
        return Err(meta.error("duplicate `#[config]` key"));
    }

    *slot = Some(value);

    Ok(())
}

fn unknown_key(meta: &ParseNestedMeta, position: &str, accepted: &str) -> syn::Error {
    let key = meta
        .path
        .get_ident()
        .map_or_else(|| "this key".to_string(), |ident| format!("`{ident}`"));

    meta.error(format!(
        "unknown `#[config]` key {key} on a {position}; expected {accepted}"
    ))
}

#[cfg(test)]
mod tests;
