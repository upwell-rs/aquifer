use super::{Alpha, Beta, Delta, Epsilon, Gamma, Zeta, ids};
use crate::format::{Cons, Enabled, FormatSet, Nil};

#[test]
fn enabled_lists_the_enabled_formats_toml_first() {
    let expected: Vec<&str> = [
        cfg!(feature = "toml").then_some("toml"),
        cfg!(feature = "yaml").then_some("yaml"),
    ]
    .into_iter()
    .flatten()
    .collect();

    assert_eq!(ids::<Enabled>(), expected);
}

#[test]
fn the_empty_set_has_no_formats() {
    assert_eq!(Nil::LEN, 0);
    assert!(ids::<Nil>().is_empty());
}

#[test]
fn a_cons_list_lists_its_head_first() {
    assert_eq!(ids::<Cons<Beta, Cons<Alpha, Nil>>>(), ["beta", "alpha"]);
}

#[test]
fn a_tuple_lists_its_formats_in_order() {
    assert_eq!(ids::<(Alpha,)>(), ["alpha"]);
    assert_eq!(ids::<(Beta, Alpha)>(), ["beta", "alpha"]);
    assert_eq!(ids::<(Alpha, Beta, Gamma)>(), ["alpha", "beta", "gamma"]);
    assert_eq!(
        ids::<(Alpha, Beta, Gamma, Delta)>(),
        ["alpha", "beta", "gamma", "delta"]
    );
    assert_eq!(
        ids::<(Alpha, Beta, Gamma, Delta, Epsilon)>(),
        ["alpha", "beta", "gamma", "delta", "epsilon"]
    );
    assert_eq!(
        ids::<(Zeta, Epsilon, Delta, Gamma, Beta, Alpha)>(),
        ["zeta", "epsilon", "delta", "gamma", "beta", "alpha"]
    );
}

#[test]
fn a_set_nests_inside_a_cons_list() {
    assert_eq!(
        ids::<Cons<Gamma, (Alpha, Beta)>>(),
        ["gamma", "alpha", "beta"]
    );
}

#[test]
#[should_panic(expected = "past the end of the format set")]
fn an_index_past_a_cons_list_panics() {
    <Cons<Alpha, Nil>>::format(1);
}

#[test]
#[should_panic(expected = "past the end of the format set")]
fn an_index_past_a_tuple_panics() {
    <(Alpha, Beta)>::format(2);
}
