//! The shape of a set: its length, the extensions it searches, in order, and the id of the
//! format each lookup picks.

use super::{Alpha, Beta, Delta, Epsilon, Gamma, Zeta, claimant, first};
use crate::format::{Cons, Enabled, Format, FormatId, FormatSet, Nil};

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
    fn is_toml(_: std::marker::PhantomData<crate::format::Toml>) {}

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

#[test]
fn id_by_extension_names_the_format_that_parses_the_extension() {
    let cases: [(&str, Option<FormatId>, Option<String>); 4] = [
        ("a", Some(Alpha::ID), claimant::<(Alpha, Beta)>("a")),
        ("b", Some(Beta::ID), claimant::<(Alpha, Beta)>("b")),
        (
            "shared",
            Some(Alpha::ID),
            claimant::<(Alpha, Beta)>("shared"),
        ),
        ("x", None, claimant::<(Alpha, Beta)>("x")),
    ];

    for (extension, expected, parsed_by) in cases {
        assert_eq!(<(Alpha, Beta)>::id_by_extension(extension), expected);
        assert_eq!(
            parsed_by,
            expected.map(|id| id.as_str().to_string()),
            "{extension}"
        );
    }

    assert_eq!(<(Beta, Alpha)>::id_by_extension("shared"), Some(Beta::ID));
}

#[test]
fn id_by_extension_recurses_through_every_shape_of_set() {
    assert_eq!(Nil::id_by_extension("a"), None);
    assert_eq!(Alpha::id_by_extension("shared"), Some(Alpha::ID));
    assert_eq!(Alpha::id_by_extension("c"), None);
    assert_eq!(
        <Cons<Gamma, (Delta, Epsilon)>>::id_by_extension("e"),
        Some(Epsilon::ID)
    );
    assert_eq!(
        <(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>::id_by_extension("a"),
        Some(Alpha::ID)
    );
}

#[test]
fn first_id_names_the_format_that_parses_first() {
    assert_eq!(Nil::first_id(), None);
    assert_eq!(first::<Nil>(), None);
    assert_eq!(Alpha::first_id(), Some(Alpha::ID));
    assert_eq!(<Cons<Gamma, (Delta, Epsilon)>>::first_id(), Some(Gamma::ID));
    assert_eq!(<(Zeta, Alpha)>::first_id(), Some(Zeta::ID));
    assert_eq!(first::<(Zeta, Alpha)>().as_deref(), Some("zeta"));
}

#[test]
fn parse_by_id_parses_with_the_format_of_that_id_in_every_shape_of_set() {
    let parsed = |parsed: Option<Result<_, _>>| parsed.map(super::parsed_id);

    assert_eq!(parsed(Nil::parse_by_id(Alpha::ID, "")), None);
    assert_eq!(
        parsed(Alpha::parse_by_id(Alpha::ID, "")).as_deref(),
        Some("alpha")
    );
    assert_eq!(parsed(Alpha::parse_by_id(Beta::ID, "")), None);
    assert_eq!(
        parsed(<Cons<Gamma, (Delta, Epsilon)>>::parse_by_id(
            Epsilon::ID,
            ""
        ))
        .as_deref(),
        Some("epsilon")
    );
    assert_eq!(
        parsed(<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>::parse_by_id(
            Alpha::ID,
            ""
        ))
        .as_deref(),
        Some("alpha")
    );
    assert_eq!(parsed(<(Alpha, Beta)>::parse_by_id(Zeta::ID, "")), None);
}
