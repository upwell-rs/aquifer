//! The shape of a set: its length and the extensions it searches, in order.

use super::{Alpha, Beta, Delta, Epsilon, Gamma, Zeta};
use crate::format::{Cons, Enabled, FormatSet, Nil};

#[test]
fn enabled_searches_the_enabled_formats_toml_first() {
    let formats: [(bool, &[&str]); 6] = [
        (cfg!(feature = "toml"), &["toml"]),
        (cfg!(feature = "yaml"), &["yaml", "yml"]),
        (cfg!(feature = "sonic-rs"), &["json"]),
        (cfg!(feature = "json"), &["json"]),
        (cfg!(feature = "json5"), &["json5"]),
        (cfg!(feature = "ron"), &["ron"]),
    ];
    let mut expected: Vec<&str> = Vec::new();
    for extension in formats
        .iter()
        .filter(|(enabled, _)| *enabled)
        .flat_map(|(_, extensions)| extensions.iter())
    {
        if !expected.contains(extension) {
            expected.push(extension);
        }
    }

    assert_eq!(Enabled::extensions(), expected);
    assert_eq!(
        Enabled::LEN,
        formats.iter().filter(|(enabled, _)| *enabled).count()
    );
}

/// With `toml` the only format feature (the default features), `Enabled` is `Toml` itself: this
/// compiles only if the two are the same type.
#[cfg(all(
    feature = "toml",
    not(any(
        feature = "yaml",
        feature = "json",
        feature = "json5",
        feature = "ron",
        feature = "sonic-rs"
    ))
))]
#[test]
fn enabled_with_one_format_feature_is_that_format() {
    fn is_toml(_: std::marker::PhantomData<crate::Toml>) {}

    is_toml(std::marker::PhantomData::<Enabled>);
}

#[test]
fn the_empty_set_claims_nothing() {
    assert_eq!(Nil::LEN, 0);
    assert!(Nil::extensions().is_empty());
}

#[test]
fn a_single_format_is_a_set_of_one() {
    assert_eq!(Alpha::LEN, 1);
    assert_eq!(Alpha::extensions(), ["a", "shared"]);
}

#[test]
fn a_cons_list_searches_its_head_first() {
    assert_eq!(<Cons<Gamma, Cons<Delta, Nil>>>::LEN, 2);
    assert_eq!(<Cons<Gamma, Cons<Delta, Nil>>>::extensions(), ["c", "d"]);
}

#[test]
fn an_extension_already_claimed_is_searched_once() {
    assert_eq!(<(Alpha, Beta)>::extensions(), ["a", "shared", "b"]);
    assert_eq!(<(Beta, Alpha)>::extensions(), ["b", "shared", "a"]);
}

#[test]
fn a_format_listed_twice_is_searched_once() {
    assert_eq!(
        <Cons<Alpha, (Gamma, Alpha)>>::extensions(),
        ["a", "shared", "c"]
    );
}

#[test]
fn a_tuple_searches_its_formats_in_order() {
    assert_eq!(<(Alpha,)>::extensions(), ["a", "shared"]);
    assert_eq!(<(Gamma, Delta)>::extensions(), ["c", "d"]);
    assert_eq!(<(Gamma, Delta, Epsilon)>::extensions(), ["c", "d", "e"]);
    assert_eq!(
        <(Gamma, Delta, Epsilon, Zeta)>::extensions(),
        ["c", "d", "e", "z"]
    );
    assert_eq!(
        <(Gamma, Delta, Epsilon, Zeta, Alpha)>::extensions(),
        ["c", "d", "e", "z", "a", "shared"]
    );
    assert_eq!(
        <(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>::extensions(),
        ["z", "e", "d", "c", "b", "shared", "a"]
    );
    assert_eq!(<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>::LEN, 6);
}

#[test]
fn a_set_nests_inside_a_cons_list() {
    assert_eq!(<Cons<Gamma, (Delta, Epsilon)>>::LEN, 3);
    assert_eq!(
        <Cons<Gamma, (Delta, Epsilon)>>::extensions(),
        ["c", "d", "e"]
    );
}
