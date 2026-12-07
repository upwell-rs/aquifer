use syn::{DeriveInput, parse_quote};

use crate::config::expand;

fn expansion(item: &DeriveInput) -> String {
    expand(item).expect("the derive expands").to_string()
}

fn error_of(item: &DeriveInput) -> String {
    match expand(item) {
        Ok(_) => panic!("expected the derive to be rejected"),
        Err(error) => error.to_string(),
    }
}

#[cfg(feature = "validate")]
#[test]
fn expands_hook_and_rules() {
    let item: DeriveInput = parse_quote! {
        #[config(validate)]
        struct Server {
            #[validate(range(min = 1, max = 65535))]
            port: u16,
        }
    };

    let tokens = expansion(&item);

    assert!(tokens.contains("fn validate"), "{tokens}");
    assert!(
        tokens.contains(":: aquifer :: __private :: vetter"),
        "{tokens}"
    );
    assert!(
        tokens.contains(":: aquifer :: __private :: invalid_from_vetter"),
        "{tokens}"
    );
    assert!(tokens.contains("RuleTable for Server"), "{tokens}");
    assert!(
        !tokens.contains("if_async"),
        "`no_async` leaves the async impl out: {tokens}"
    );
}

#[cfg(feature = "validate")]
#[test]
fn vetter_input_names_the_root_and_no_async() {
    let item: DeriveInput = parse_quote! {
        #[config(validate)]
        struct Server {
            port: u16,
        }
    };
    let root = crate::root::Root::new(None);

    let input = super::vetter_input(&item, &root);
    let added = input
        .attrs
        .last()
        .map(|attr| quote::ToTokens::to_token_stream(attr).to_string());

    assert_eq!(input.attrs.len(), item.attrs.len() + 1);
    assert_eq!(
        added.as_deref(),
        Some("# [validate (crate = :: aquifer :: __private :: vetter , no_async)]")
    );
}

#[cfg(feature = "validate")]
#[test]
fn crate_path_is_used() {
    let item: DeriveInput = parse_quote! {
        #[config(crate = ::facade::aquifer, validate)]
        struct Server {
            #[validate(range(min = 1))]
            port: u16,
        }
    };

    let tokens = expansion(&item);
    let elsewhere = tokens.replace(":: facade :: aquifer :: __private :: vetter", "");

    assert!(
        tokens.contains(":: facade :: aquifer :: __private :: vetter"),
        "{tokens}"
    );
    assert!(!elsewhere.contains("vetter ::"), "{elsewhere}");
}

#[cfg(feature = "validate")]
#[test]
fn enum_is_spanned_error() {
    let item: DeriveInput = parse_quote! {
        #[derive(serde::Deserialize)]
        #[config(validate)]
        enum Mode {
            Fast,
            Slow,
        }
    };

    let error = error_of(&item);

    assert!(error.contains("structs only"), "{error}");
}

#[cfg(not(feature = "validate"))]
#[test]
fn needs_feature() {
    let item: DeriveInput = parse_quote! {
        #[config(validate)]
        struct Server {
            port: u16,
        }
    };

    let error = error_of(&item);

    assert!(error.contains("`validate` feature"), "{error}");
}

#[test]
fn without_flag_no_validate() {
    let item: DeriveInput = parse_quote! {
        struct Server {
            #[validate(range(min = 1))]
            port: u16,
        }
    };

    let tokens = expansion(&item);

    assert!(!tokens.contains("fn validate"), "{tokens}");
    assert!(!tokens.contains("vetter"), "{tokens}");
}
