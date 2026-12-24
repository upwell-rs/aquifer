//! The shape of a set: its length, the extensions it searches, in order, and the id of the
//! format each lookup picks.

use super::{Alpha, Beta, Delta, Epsilon, Gamma, Zeta, claimant, first};
use crate::format::{
    Cons, Enabled, Format, FormatId, FormatSet, Nil, extensions, first_id, parse_by_id,
    writer_by_extension,
};

#[test]
fn enabled_searches_the_enabled_formats_toml_first() {
    let formats: [(bool, &[&str]); 6] = [
        (cfg!(feature = "toml"), &["toml"]),
        (cfg!(feature = "yaml"), &["yaml", "yml"]),
        (cfg!(feature = "sonic-rs"), &["json"]),
        (cfg!(feature = "json"), &["json"]),
        (cfg!(feature = "json5"), &["json5", "json"]),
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

    assert_eq!(extensions::<Enabled>(), expected);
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
    assert!(extensions::<Nil>().is_empty());
}

#[test]
fn a_single_format_is_a_set_of_one() {
    assert_eq!(Alpha::LEN, 1);
    assert_eq!(extensions::<Alpha>(), ["a", "shared"]);
}

#[test]
fn a_cons_list_searches_its_head_first() {
    assert_eq!(<Cons<Gamma, Cons<Delta, Nil>>>::LEN, 2);
    assert_eq!(extensions::<Cons<Gamma, Cons<Delta, Nil>>>(), ["c", "d"]);
}

#[test]
fn an_extension_already_claimed_is_searched_once() {
    assert_eq!(extensions::<(Alpha, Beta)>(), ["a", "shared", "b"]);
    assert_eq!(extensions::<(Beta, Alpha)>(), ["b", "shared", "a"]);
}

#[test]
fn a_format_listed_twice_is_searched_once() {
    assert_eq!(
        extensions::<Cons<Alpha, (Gamma, Alpha)>>(),
        ["a", "shared", "c"]
    );
}

#[test]
fn a_tuple_searches_its_formats_in_order() {
    assert_eq!(extensions::<(Alpha,)>(), ["a", "shared"]);
    assert_eq!(extensions::<(Gamma, Delta)>(), ["c", "d"]);
    assert_eq!(extensions::<(Gamma, Delta, Epsilon)>(), ["c", "d", "e"]);
    assert_eq!(
        extensions::<(Gamma, Delta, Epsilon, Zeta)>(),
        ["c", "d", "e", "z"]
    );
    assert_eq!(
        extensions::<(Gamma, Delta, Epsilon, Zeta, Alpha)>(),
        ["c", "d", "e", "z", "a", "shared"]
    );
    assert_eq!(
        extensions::<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>(),
        ["z", "e", "d", "c", "b", "shared", "a"]
    );
    assert_eq!(<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>::LEN, 6);
}

#[test]
fn a_set_nests_inside_a_cons_list() {
    assert_eq!(<Cons<Gamma, (Delta, Epsilon)>>::LEN, 3);
    assert_eq!(
        extensions::<Cons<Gamma, (Delta, Epsilon)>>(),
        ["c", "d", "e"]
    );
}

#[test]
fn writer_by_extension_names_the_claimant_of_the_extension() {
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
        assert_eq!(writer_by_extension::<(Alpha, Beta)>(extension), expected);
        assert_eq!(
            parsed_by,
            expected.map(|id| id.as_str().to_string()),
            "{extension}"
        );
    }

    assert_eq!(
        writer_by_extension::<(Beta, Alpha)>("shared"),
        Some(Beta::ID)
    );
}

#[test]
fn writer_by_extension_searches_every_shape_of_set() {
    assert_eq!(writer_by_extension::<Nil>("a"), None);
    assert_eq!(writer_by_extension::<Alpha>("shared"), Some(Alpha::ID));
    assert_eq!(writer_by_extension::<Alpha>("c"), None);
    assert_eq!(
        writer_by_extension::<Cons<Gamma, (Delta, Epsilon)>>("e"),
        Some(Epsilon::ID)
    );
    assert_eq!(
        writer_by_extension::<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>("a"),
        Some(Alpha::ID)
    );
}

#[test]
fn first_id_names_the_format_that_parses_first() {
    assert_eq!(first_id::<Nil>(), None);
    assert_eq!(first::<Nil>(), None);
    assert_eq!(first_id::<Alpha>(), Some(Alpha::ID));
    assert_eq!(first_id::<Cons<Gamma, (Delta, Epsilon)>>(), Some(Gamma::ID));
    assert_eq!(first_id::<(Zeta, Alpha)>(), Some(Zeta::ID));
    assert_eq!(first::<(Zeta, Alpha)>().as_deref(), Some("zeta"));
}

#[test]
fn parse_by_id_parses_with_the_format_of_that_id_in_every_shape_of_set() {
    let parsed = |parsed: Option<Result<_, _>>| parsed.map(super::parsed_id);

    assert_eq!(parsed(parse_by_id::<Nil>(Alpha::ID, "")), None);
    assert_eq!(
        parsed(parse_by_id::<Alpha>(Alpha::ID, "")).as_deref(),
        Some("alpha")
    );
    assert_eq!(parsed(parse_by_id::<Alpha>(Beta::ID, "")), None);
    assert_eq!(
        parsed(parse_by_id::<Cons<Gamma, (Delta, Epsilon)>>(
            Epsilon::ID,
            ""
        ))
        .as_deref(),
        Some("epsilon")
    );
    assert_eq!(
        parsed(parse_by_id::<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>(
            Alpha::ID,
            ""
        ))
        .as_deref(),
        Some("alpha")
    );
    assert_eq!(parsed(parse_by_id::<(Alpha, Beta)>(Zeta::ID, "")), None);
}
