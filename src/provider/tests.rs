use std::error::Error;
use std::io;

use super::ProviderError;

#[test]
fn constructors_build_the_matching_variant_without_a_cause() {
    let not_found = ProviderError::not_found();
    let auth = ProviderError::auth();
    let timeout = ProviderError::timeout();
    let unavailable = ProviderError::unavailable();

    assert!(matches!(
        not_found,
        ProviderError::NotFound { source: None }
    ));
    assert!(matches!(auth, ProviderError::Auth { source: None }));
    assert!(matches!(timeout, ProviderError::Timeout { source: None }));
    assert!(matches!(
        unavailable,
        ProviderError::Unavailable { source: None }
    ));
}

#[test]
fn with_source_exposes_the_typed_cause_through_source() {
    let cause = io::Error::new(io::ErrorKind::ConnectionRefused, "vault down");

    let error = ProviderError::unavailable().with_source(cause);

    let source = error.source().expect("the error carries its cause");
    let io_error = source
        .downcast_ref::<io::Error>()
        .expect("the cause keeps its type");
    assert_eq!(io_error.kind(), io::ErrorKind::ConnectionRefused);
    assert!(matches!(error, ProviderError::Unavailable { .. }));
}

#[test]
fn an_error_without_a_cause_has_no_source() {
    let error = ProviderError::auth();

    assert!(error.source().is_none());
}

#[test]
fn display_names_the_failure_kind_only() {
    let not_found = ProviderError::not_found().to_string();
    let auth = ProviderError::auth().to_string();
    let timeout = ProviderError::timeout().to_string();
    let unavailable = ProviderError::unavailable().to_string();

    assert_eq!(not_found, "the backing item was not found");
    assert_eq!(auth, "authentication or authorization failed");
    assert_eq!(timeout, "the backing store timed out");
    assert_eq!(unavailable, "the backing store is unavailable");
}
