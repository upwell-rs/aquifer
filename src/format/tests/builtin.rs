//! The built-in formats, each behind its feature.

use std::error::Error;

#[cfg(any(feature = "toml", feature = "yaml"))]
use crate::format::{Format, FormatSet};
use crate::{TemplateError, TemplateErrorKind};

/// Asserts `error` is a syntax error whose source chain holds the parser's typed `E`.
pub(super) fn assert_syntax_source<E: Error + 'static>(error: TemplateError) {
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
fn toml_alone_parses_toml_files() {
    let parsed = crate::Toml::parse_by_extension("toml", "a = 1");

    assert!(matches!(parsed, Some(Ok(_))), "{parsed:?}");
    assert_eq!(crate::Toml::extensions(), ["toml"]);
    assert!(crate::Toml::parse_by_extension("yaml", "a: 1").is_none());
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_alone_parses_yaml_and_yml_files() {
    let yaml = crate::Yaml::parse_by_extension("yaml", "a: 1");
    let yml = crate::Yaml::parse_by_extension("yml", "a: 1");

    assert!(matches!(yaml, Some(Ok(_))), "{yaml:?}");
    assert!(matches!(yml, Some(Ok(_))), "{yml:?}");
    assert_eq!(crate::Yaml::extensions(), ["yaml", "yml"]);
    assert!(crate::Yaml::parse_by_extension("toml", "a = 1").is_none());
}
