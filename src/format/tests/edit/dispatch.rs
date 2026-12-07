//! Static edit dispatch: the format of a set whose id the write target names edits it.

use super::super::{Alpha, Beta, Delta, Epsilon, Gamma, Zeta};
use crate::format::{Cons, EditSet, Edits, Enabled, Format, FormatId, Nil};

/// What the format of `S` with id `format` writes for an empty edit, which is its own id, or
/// `None` when no format of `S` has that id.
fn editor<S: EditSet>(format: FormatId) -> Option<String> {
    S::edit(format, "", &Edits::new("config"))
        .map(|edited| edited.expect("a test format edits any document"))
}

#[test]
fn the_format_with_the_targets_id_edits_it() {
    assert_eq!(
        editor::<Cons<Alpha, Cons<Beta, Nil>>>(Beta::ID).as_deref(),
        Some("beta")
    );
    assert_eq!(
        editor::<Cons<Beta, Cons<Alpha, Nil>>>(Alpha::ID).as_deref(),
        Some("alpha")
    );
}

#[test]
fn a_tuple_edits_like_its_cons_list() {
    assert_eq!(editor::<(Alpha,)>(Alpha::ID).as_deref(), Some("alpha"));
    assert_eq!(editor::<(Alpha, Beta)>(Beta::ID).as_deref(), Some("beta"));
    assert_eq!(
        editor::<(Alpha, Beta, Gamma)>(Gamma::ID).as_deref(),
        Some("gamma")
    );
    assert_eq!(
        editor::<(Alpha, Beta, Gamma, Delta)>(Delta::ID).as_deref(),
        Some("delta")
    );
    assert_eq!(
        editor::<(Alpha, Beta, Gamma, Delta, Epsilon)>(Epsilon::ID).as_deref(),
        Some("epsilon")
    );
    assert_eq!(
        editor::<(Alpha, Beta, Gamma, Delta, Epsilon, Zeta)>(Zeta::ID).as_deref(),
        Some("zeta")
    );
    assert_eq!(
        editor::<Cons<Gamma, (Beta, Alpha)>>(Alpha::ID).as_deref(),
        Some("alpha")
    );
}

#[test]
fn a_single_format_edits_only_its_own_id() {
    assert_eq!(editor::<Alpha>(Alpha::ID).as_deref(), Some("alpha"));
    assert_eq!(editor::<Alpha>(Beta::ID), None);
}

#[test]
fn an_id_outside_the_set_is_not_edited() {
    assert_eq!(editor::<(Alpha, Beta)>(Gamma::ID), None);
    assert_eq!(editor::<Nil>(Alpha::ID), None);
    assert_eq!(editor::<Enabled>(FormatId::new("no-such-format")), None);
}
