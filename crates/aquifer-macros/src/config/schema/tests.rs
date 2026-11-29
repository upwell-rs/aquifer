use syn::parse_quote;

use super::*;

#[test]
fn type_text_reads_like_source() {
    let ty: Type = parse_quote!(Option<std::collections::BTreeMap<String, Vec<&'static str>>>);

    assert_eq!(
        type_text(&ty),
        "Option<std::collections::BTreeMap<String, Vec<&'static str>>>"
    );
}

#[test]
fn doc_text_joins_lines_without_the_doc_comment_space() {
    let item: DeriveInput = parse_quote! {
        /// The listen address.
        ///
        /// Accepts `${..}` templates.
        struct Http;
    };

    assert_eq!(
        doc_text(&item.attrs),
        "The listen address.\n\nAccepts `${..}` templates."
    );
}

#[test]
fn only_option_types_are_optional() {
    let optional: Type = parse_quote!(Option<u16>);
    let plain: Type = parse_quote!(u16);

    assert!(is_option(&optional));
    assert!(!is_option(&plain));
}
