//! Provider and parser errors reaching `ConfigManager` callers with their typed sources.

use std::borrow::Cow;
use std::collections::HashMap;
use std::error::Error;
use std::fs;

use super::super::ConfigManager;
use crate::Toml;
use crate::format::{FormatError, Location};
use crate::managed::{ConfigError, ConfigErrorKind};
use crate::{Files, MapResolver, ProviderError, Resolver, ResolverChain};
use tempfile::Builder;

/// A way to build a provider error and the predicate that recognises its variant.
type Case = (fn() -> ProviderError, fn(&ProviderError) -> bool);

/// A resolver that owns every key and always fails with a chosen error.
struct Failing(fn() -> ProviderError);

impl Resolver for Failing {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Err((self.0)())
    }
}

fn find_source<'a, E: Error + 'static>(error: &'a (dyn Error + 'static)) -> Option<&'a E> {
    let mut current = Some(error);

    while let Some(error) = current {
        if let Some(found) = error.downcast_ref::<E>() {
            return Some(found);
        }

        current = error.source();
    }

    None
}

fn manager_with(
    contents: &str,
    resolvers: ResolverChain,
) -> Result<ConfigManager<Toml>, ConfigError> {
    let directory = Builder::new()
        .prefix("aquifer-provider-")
        .tempdir()
        .expect("create isolated config directory");
    fs::write(directory.path().join("application.toml"), contents).expect("write config");

    ConfigManager::builder()
        .formats::<Toml>()
        .resolvers(resolvers)
        .plan(Files::new(directory.path(), "application"))
        .load()
}

#[test]
fn a_failing_resolver_fails_get_with_a_substitution_error_naming_the_variant() {
    let cases: [Case; 4] = [
        (ProviderError::not_found, |e| {
            matches!(e, ProviderError::NotFound { .. })
        }),
        (ProviderError::auth, |e| {
            matches!(e, ProviderError::Auth { .. })
        }),
        (ProviderError::timeout, |e| {
            matches!(e, ProviderError::Timeout { .. })
        }),
        (ProviderError::unavailable, |e| {
            matches!(e, ProviderError::Unavailable { .. })
        }),
    ];

    for (make, is_expected) in cases {
        let manager = ConfigManager::<Toml>::from_str("[app]\npassword = \"${DB_PASSWORD}\"\n")
            .expect("parse inline config")
            .with_resolvers(ResolverChain(vec![Box::new(Failing(make))]));

        let result = manager.get::<HashMap<String, String>>("app");

        let error = result.expect_err("the provider error fails the read");
        assert!(
            matches!(error.kind(), ConfigErrorKind::Substitution { .. }),
            "{error:?}"
        );
        let found = find_source::<ProviderError>(&error).expect("ProviderError in the chain");
        assert!(is_expected(found), "{found:?}");
    }
}

/// The whole chain a caller would log (#58): a typed `FormatError` with the location, and no
/// link that quotes the file, whose broken line holds a secret.
#[test]
fn a_toml_syntax_error_reaches_the_caller_without_quoting_the_file() {
    let planted = "hunter2-planted";
    let resolvers = ResolverChain(vec![Box::new(MapResolver(HashMap::new()))]);

    let result = manager_with(&format!("[app]\npassword = {planted}\n"), resolvers);

    let error = result.err().expect("the file does not parse");
    assert!(
        matches!(error.kind(), ConfigErrorKind::Parse { .. }),
        "{error:?}"
    );

    let syntax = find_source::<FormatError>(&error).expect("a FormatError in the chain");
    assert!(syntax.source().is_none());
    assert_eq!(
        syntax.location(),
        Some(Location {
            line: 2,
            column: 12
        })
    );

    let mut current: Option<&dyn Error> = Some(&error);
    while let Some(link) = current {
        assert!(!link.to_string().contains(planted), "{link}");

        current = link.source();
    }
    assert!(!format!("{error:?}").contains(planted), "{error:?}");
}
