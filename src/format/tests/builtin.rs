//! The built-in formats, each behind its feature.

use std::error::Error;

use super::ids;
use crate::format::{AnyFormat, Format};
use crate::{TemplateError, TemplateErrorKind};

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
    let result = crate::Yaml::parse("a: [unclosed");

    let error = result.expect_err("the document does not parse");

    assert_syntax_source::<serde_yaml_ng::Error>(error);
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_syntax_error_is_a_typed_syntax_kind() {
    let result = crate::Toml::parse("a = ");

    let error = result.expect_err("the document does not parse");

    assert_syntax_source::<toml::de::Error>(error);
}

#[cfg(feature = "toml")]
#[test]
fn toml_claims_the_toml_extension() {
    let format = AnyFormat::of::<crate::Toml>();

    assert_eq!(format.id().as_str(), "toml");
    assert_eq!(format.extensions(), ["toml"]);
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_claims_the_yaml_and_yml_extensions() {
    let format = AnyFormat::of::<crate::Yaml>();

    assert_eq!(format.id().as_str(), "yaml");
    assert_eq!(format.extensions(), ["yaml", "yml"]);
}

#[cfg(feature = "toml")]
#[test]
fn toml_alone_is_a_set_until_the_manager_drops_its_parameter() {
    assert_eq!(ids::<crate::Toml>(), ["toml"]);
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_alone_is_a_set_until_the_manager_drops_its_parameter() {
    assert_eq!(ids::<crate::Yaml>(), ["yaml"]);
}
