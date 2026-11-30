//! Provider and parser errors reaching `ConfigManager` callers with their typed sources.

use std::borrow::Cow;
use std::collections::HashMap;
use std::error::Error;
use std::fs;

use super::super::ConfigManager;
use crate::Toml;
use crate::managed::ConfigError;
use crate::{MapResolver, ProviderError, Resolver, ResolverChain};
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

    ConfigManager::<Toml>::load_in_with_resolvers(directory.path(), &[], resolvers)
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
            matches!(error, ConfigError::Substitution { .. }),
            "{error:?}"
        );
        let found = find_source::<ProviderError>(&error).expect("ProviderError in the chain");
        assert!(is_expected(found), "{found:?}");
    }
}

#[test]
fn a_failing_resolver_for_upwell_profiles_fails_the_load_with_a_provider_error() {
    let resolvers = ResolverChain(vec![Box::new(Failing(ProviderError::timeout))]);

    let result = manager_with("[app]\nvalue = 1\n", resolvers);

    let error = result.err().expect("the load fails closed");
    assert!(
        matches!(
            &error,
            ConfigError::Provider { key, source: ProviderError::Timeout { .. } }
                if key == "UPWELL_PROFILES"
        ),
        "{error:?}"
    );
}

#[test]
fn a_toml_syntax_error_keeps_the_parser_error_in_the_source_chain() {
    let resolvers = ResolverChain(vec![Box::new(MapResolver(HashMap::new()))]);

    let result = manager_with("[app\nvalue = ", resolvers);

    let error = result.err().expect("the file does not parse");
    assert!(matches!(error, ConfigError::Parse { .. }), "{error:?}");
    assert!(find_source::<toml::de::Error>(&error).is_some());
}
