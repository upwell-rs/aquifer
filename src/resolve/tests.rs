//! Resolver chain semantics: fail closed on a provider error, defaults only on `Ok(None)`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{
    ConfigStr, ConfigValue, MapResolver, ProviderError, Resolver, ResolverChain, TemplateError,
    TemplateErrorKind, decode,
};

const SECRET: &str = "hunter2-fake-secret";

/// A way to build a provider error and the predicate that recognises its variant.
type Case = (fn() -> ProviderError, fn(&ProviderError) -> bool);

/// A resolver that owns every key and always fails with a chosen error.
struct Failing(fn() -> ProviderError);

impl Resolver for Failing {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Err((self.0)())
    }
}

/// A resolver that records that it was consulted.
struct Tripwire(Arc<AtomicBool>);

impl Resolver for Tripwire {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        self.0.store(true, Ordering::SeqCst);

        Ok(Some(Cow::Borrowed("from-second")))
    }
}

/// A resolver with no value for any key.
struct Silent;

impl Resolver for Silent {
    fn resolve(&self, _key: &str) -> Result<Option<Cow<'_, str>>, ProviderError> {
        Ok(None)
    }
}

fn template(raw: &str) -> ConfigValue {
    ConfigValue::Str(ConfigStr::parse(raw).expect("valid template"))
}

fn render(raw: &str, chain: &ResolverChain) -> Result<String, TemplateError> {
    let value = template(raw);

    decode(&value, chain)
}

fn provider_error<'a>(error: &'a (dyn Error + 'static)) -> Option<&'a ProviderError> {
    let mut current = Some(error);

    while let Some(error) = current {
        if let Some(found) = error.downcast_ref::<ProviderError>() {
            return Some(found);
        }

        current = error.source();
    }

    None
}

fn display_chain(error: &(dyn Error + 'static)) -> String {
    let mut messages = vec![error.to_string()];
    let mut current = error.source();

    while let Some(error) = current {
        messages.push(error.to_string());
        current = error.source();
    }

    messages.join(" | ")
}

#[test]
fn a_provider_error_stops_the_chain_before_later_resolvers() {
    let consulted = Arc::new(AtomicBool::new(false));
    let chain = ResolverChain(vec![
        Box::new(Failing(ProviderError::unavailable)),
        Box::new(Tripwire(consulted.clone())),
    ]);

    let result = chain.resolve("DB_PASSWORD");

    assert!(matches!(result, Err(ProviderError::Unavailable { .. })));
    assert!(!consulted.load(Ordering::SeqCst), "second resolver ran");
}

#[test]
fn ok_none_moves_on_to_the_next_resolver() {
    let consulted = Arc::new(AtomicBool::new(false));
    let chain = ResolverChain(vec![
        Box::new(Silent),
        Box::new(Tripwire(consulted.clone())),
    ]);

    let result = chain.resolve("DB_PASSWORD").expect("no provider error");

    assert_eq!(result.as_deref(), Some("from-second"));
    assert!(consulted.load(Ordering::SeqCst));
}

#[test]
fn a_provider_error_does_not_fall_back_to_the_inline_default() {
    let chain = ResolverChain(vec![Box::new(Failing(ProviderError::not_found))]);

    let error = render("${DB_PASSWORD:fallback}", &chain).expect_err("provider error propagates");

    let kind: &TemplateErrorKind = match &error {
        TemplateError::Bare(kind) => kind,
        TemplateError::At { kind, .. } => kind,
    };
    assert!(
        matches!(kind, TemplateErrorKind::Provider { key, .. } if key == "DB_PASSWORD"),
        "{error:?}"
    );
    assert!(matches!(
        provider_error(&error),
        Some(ProviderError::NotFound { .. })
    ));
}

#[test]
fn ok_none_from_every_resolver_still_uses_the_inline_default() {
    let chain = ResolverChain(vec![Box::new(Silent), Box::new(Silent)]);

    let rendered = render("${DB_PASSWORD:fallback}", &chain).expect("default applies");

    assert_eq!(rendered, "fallback");
}

#[test]
fn every_provider_variant_is_reachable_through_the_source_chain() {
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
        let chain = ResolverChain(vec![Box::new(Failing(make))]);

        let error = render("${TOKEN}", &chain).expect_err("provider error propagates");

        let found = provider_error(&error).expect("ProviderError in the chain");
        assert!(is_expected(found), "{found:?}");
    }
}

#[test]
fn error_messages_never_contain_a_resolved_value() {
    let secrets = HashMap::from([("TOKEN".to_string(), SECRET.to_string())]);
    let chain = ResolverChain(vec![Box::new(MapResolver(secrets))]);
    let failing = ResolverChain(vec![Box::new(Failing(|| {
        ProviderError::auth().with_source(std::io::Error::other("denied"))
    }))]);

    let unparsable: Result<u16, TemplateError> = decode(&template("${TOKEN}"), &chain);
    let denied = render("${TOKEN}", &failing);

    let parse_error = unparsable.expect_err("a secret is not a u16");
    let provider = denied.expect_err("provider error propagates");
    assert!(!display_chain(&parse_error).contains(SECRET));
    assert!(!display_chain(&provider).contains(SECRET));
}
