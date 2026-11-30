#[cfg(any(feature = "toml", feature = "yaml"))]
use std::error::Error;

#[cfg(any(feature = "toml", feature = "yaml"))]
use crate::{TemplateError, TemplateErrorKind};

#[cfg(any(feature = "toml", feature = "yaml"))]
fn assert_syntax_source<E: Error + 'static>(error: TemplateError) {
    let kind = match &error {
        TemplateError::Bare(kind) | TemplateError::At { kind, .. } => kind,
    };
    assert!(matches!(kind, TemplateErrorKind::Syntax(_)), "{error:?}");

    let mut current = error.source();
    while let Some(source) = current {
        if source.downcast_ref::<E>().is_some() {
            return;
        }

        current = source.source();
    }

    panic!("no {} in the source chain", std::any::type_name::<E>());
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_syntax_error_keeps_the_parser_error_in_the_source_chain() {
    let result = crate::format::yaml::from_str("a: [unclosed");

    let error = result.expect_err("the document does not parse");

    assert_syntax_source::<serde_yaml_ng::Error>(error);
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_syntax_error_is_a_typed_syntax_kind() {
    let result = crate::format::toml::from_str("a = ");

    let error = result.expect_err("the document does not parse");

    assert_syntax_source::<toml::de::Error>(error);
}
