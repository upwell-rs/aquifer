use quote::ToTokens;
use syn::{DeriveInput, Field, Variant, parse_quote};

use super::*;

fn error_of<T>(result: syn::Result<T>) -> String {
    match result {
        Ok(_) => panic!("expected the attribute to be rejected"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn container_keys_are_read_across_attributes() {
    let item: DeriveInput = parse_quote! {
        #[config(name = "Http", path = "app.http")]
        #[config(crate = ::upwell::aquifer)]
        struct Http;
    };

    let args = ContainerArgs::parse(&item.attrs).expect("parse container keys");

    assert_eq!(args.name.map(|name| name.value()).as_deref(), Some("Http"));
    assert_eq!(
        args.path.map(|path| path.value()).as_deref(),
        Some("app.http")
    );
    assert_eq!(
        args.krate
            .map(|krate| krate.to_token_stream().to_string())
            .as_deref(),
        Some(":: upwell :: aquifer")
    );
}

#[test]
fn container_without_config_attributes_has_no_keys() {
    let item: DeriveInput = parse_quote!(
        struct Http;
    );

    let args = ContainerArgs::parse(&item.attrs).expect("parse container keys");

    assert!(args.name.is_none() && args.path.is_none() && args.krate.is_none());
}

#[test]
fn unknown_and_duplicate_container_keys_are_rejected() {
    let unknown: DeriveInput = parse_quote!(
        #[config(default = "1")]
        struct Http;
    );
    let duplicate: DeriveInput = parse_quote!(
        #[config(path = "a")]
        #[config(path = "b")]
        struct Http;
    );

    assert_eq!(
        error_of(ContainerArgs::parse(&unknown.attrs)),
        "unknown `#[config]` key `default` on a type; expected `name`, `path` or `crate`"
    );
    assert_eq!(
        error_of(ContainerArgs::parse(&duplicate.attrs)),
        "duplicate `#[config]` key"
    );
}

#[test]
fn a_field_default_is_its_template() {
    let defaulted: Field = parse_quote!(#[config(default = "${PORT:8080}")] port: u16);
    let plain: Field = parse_quote!(port: u16);

    let template = field_default(&defaulted.attrs).expect("parse field default");

    assert_eq!(
        template.map(|lit| lit.value()).as_deref(),
        Some("${PORT:8080}")
    );
    assert!(
        field_default(&plain.attrs)
            .expect("parse plain field")
            .is_none()
    );
}

#[test]
fn a_field_default_needs_a_template_and_accepts_no_other_key() {
    let bare: Field = parse_quote!(#[config(default)] port: u16);
    let unknown: Field = parse_quote!(#[config(path = "a")] port: u16);

    assert!(
        error_of(field_default(&bare.attrs)).starts_with("a field's `default` takes a template")
    );
    assert_eq!(
        error_of(field_default(&unknown.attrs)),
        "unknown `#[config]` key `path` on a field; expected `default = \"..\"`"
    );
}

#[test]
fn a_variant_is_default_only_with_a_bare_marker() {
    let marked: Variant = parse_quote!(
        #[config(default)]
        Tcp
    );
    let plain: Variant = parse_quote!(Tcp);
    let valued: Variant = parse_quote!(
        #[config(default = "x")]
        Tcp
    );

    assert!(variant_is_default(&marked.attrs).expect("parse marked variant"));
    assert!(!variant_is_default(&plain.attrs).expect("parse plain variant"));
    assert!(
        error_of(variant_is_default(&valued.attrs))
            .starts_with("a variant's `default` takes no value")
    );
}
