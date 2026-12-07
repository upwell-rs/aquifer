//! The built-in formats, each behind its feature.

use super::syntax::syntax_error;
use crate::ParseError;
use crate::format::FormatId;
#[cfg(any(feature = "toml", feature = "yaml"))]
use crate::format::{Format, FormatSet};

/// Asserts `error` is a syntax error of `format` with no source: the parser's own error quotes
/// the document, so it is not kept.
pub(super) fn assert_syntax_error_of(format: FormatId, error: &ParseError) {
    let syntax = syntax_error(error);

    assert_eq!(syntax.format(), format, "{error:?}");
    assert!(syntax.location().is_some(), "{error:?}");
    assert!(std::error::Error::source(syntax).is_none(), "{error:?}");
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_syntax_error_is_a_yaml_syntax_error() {
    let result = crate::format::Yaml::parse("a: [unclosed");

    let error = result.expect_err("the document does not parse");

    assert_syntax_error_of(crate::format::Yaml::ID, &error);
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_syntax_error_is_a_toml_syntax_error() {
    let result = crate::format::Toml::parse("a = ");

    let error = result.expect_err("the document does not parse");

    assert_syntax_error_of(crate::format::Toml::ID, &error);
}

#[cfg(feature = "toml")]
#[test]
fn toml_alone_parses_toml_files() {
    let parsed = crate::format::Toml::parse_by_extension("toml", "a = 1");

    assert!(matches!(parsed, Some(Ok(_))), "{parsed:?}");
    assert_eq!(crate::format::Toml::extensions(), ["toml"]);
    assert!(crate::format::Toml::parse_by_extension("yaml", "a: 1").is_none());
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_alone_parses_yaml_and_yml_files() {
    let yaml = crate::format::Yaml::parse_by_extension("yaml", "a: 1");
    let yml = crate::format::Yaml::parse_by_extension("yml", "a: 1");

    assert!(matches!(yaml, Some(Ok(_))), "{yaml:?}");
    assert!(matches!(yml, Some(Ok(_))), "{yml:?}");
    assert_eq!(crate::format::Yaml::extensions(), ["yaml", "yml"]);
    assert!(crate::format::Yaml::parse_by_extension("toml", "a = 1").is_none());
}
