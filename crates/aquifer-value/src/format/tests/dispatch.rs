//! Static dispatch: which format of a set parses a file of a given extension.

use super::{Alpha, Beta, Delta, Gamma, claimant, first};
use crate::format::{Cons, Nil, claims};

#[test]
fn the_first_claimant_of_a_shared_extension_parses_it() {
    assert_eq!(
        claimant::<Cons<Alpha, Cons<Beta, Nil>>>("shared").as_deref(),
        Some("alpha")
    );
    assert_eq!(
        claimant::<Cons<Beta, Cons<Alpha, Nil>>>("shared").as_deref(),
        Some("beta")
    );
}

#[test]
fn a_later_format_parses_the_extensions_only_it_claims() {
    assert_eq!(claimant::<(Alpha, Beta)>("b").as_deref(), Some("beta"));
    assert_eq!(claimant::<(Alpha, Beta)>("a").as_deref(), Some("alpha"));
}

#[test]
fn a_tuple_dispatches_like_its_cons_list() {
    assert_eq!(claimant::<(Beta, Alpha)>("shared").as_deref(), Some("beta"));
    assert_eq!(
        claimant::<(Gamma, Delta, Beta, Alpha)>("shared").as_deref(),
        Some("beta")
    );
}

#[test]
fn a_nested_set_dispatches_after_the_head() {
    assert_eq!(
        claimant::<Cons<Gamma, (Beta, Alpha)>>("shared").as_deref(),
        Some("beta")
    );
    assert_eq!(
        claimant::<Cons<Gamma, (Beta, Alpha)>>("c").as_deref(),
        Some("gamma")
    );
}

#[test]
fn an_unclaimed_extension_is_not_parsed() {
    assert_eq!(claimant::<(Alpha, Beta)>("c"), None);
    assert!(!claims::<(Alpha, Beta)>("c"));
    assert_eq!(claimant::<Nil>("a"), None);
    assert!(!claims::<Nil>("a"));
}

#[test]
fn extensions_match_exactly() {
    assert!(claims::<Alpha>("a"));
    assert!(!claims::<Alpha>("A"));
    assert!(!claims::<Alpha>(".a"));
    assert!(!claims::<Alpha>(""));
    assert_eq!(claimant::<Alpha>("A"), None);
}

#[test]
fn a_single_format_parses_its_own_extensions() {
    assert_eq!(claimant::<Alpha>("shared").as_deref(), Some("alpha"));
    assert_eq!(claimant::<Alpha>("b"), None);
}

#[test]
fn an_in_memory_document_parses_with_the_head_of_the_set() {
    assert_eq!(first::<(Beta, Alpha)>().as_deref(), Some("beta"));
    assert_eq!(first::<Cons<Gamma, Nil>>().as_deref(), Some("gamma"));
    assert_eq!(first::<Alpha>().as_deref(), Some("alpha"));
    assert_eq!(first::<Nil>(), None);
}
