//! The agreement table's absent column: every built-in `Codec` reads a field that is absent
//! from the tree as serde's derive reads a missing one, `None` for an `Option`, also through
//! `Box` and `Secret`, and a missing-value error at the field's path for anything else. Under
//! `serde-blanket` the native side is the blanket impl, held to the same outcomes.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::time::Duration;

use serde::de::DeserializeOwned;

use super::agreement::{Outcome, compare};
use crate::{Codec, ResolverChain, Secret};

/// Reads `T` for a field absent at `field`, natively ([`Codec::absent`]) and as serde's derive
/// reads a missing field, and asserts the two agree and the outcome is `expected`.
fn check_absent<T, P>(expected: Outcome, case: &str, project: impl Fn(T) -> P)
where
    T: Codec + DeserializeOwned,
    P: PartialEq + Debug,
{
    let native = T::absent::<ResolverChain>("field");
    let serde = crate::de::absent::<T>("field");

    let outcome = compare(native, serde, case, project);

    assert_eq!(outcome, expected, "{case}: unexpected outcome");
}

/// `absent!(Type => Ok)` checks how `Type` reads for an absent field;
/// `absent!(Type => projection => Ok)` compares projected values.
macro_rules! absent {
    ($ty:ty => $project:expr => $outcome:ident) => {
        check_absent::<$ty, _>(
            Outcome::$outcome,
            concat!("absent ", stringify!($ty)),
            $project,
        )
    };
    ($ty:ty => $outcome:ident) => {
        absent!($ty => std::convert::identity => $outcome)
    };
}

#[test]
fn absent_fields_agree() {
    absent!(Option<u16> => Ok);
    absent!(Option<Vec<String>> => Ok);
    absent!(Box<Option<u8>> => Ok);
    absent!(Secret<Option<String>> => |secret: Secret<Option<String>>| secret.into_exposed() => Ok);
    absent!(u16 => Err);
    absent!(String => Err);
    absent!(Vec<u8> => Err);
    absent!(BTreeMap<String, u8> => Err);
    absent!((u8, String) => Err);
    absent!(Box<u8> => Err);
    absent!(Secret<String> => |secret: Secret<String>| secret.into_exposed() => Err);
    absent!(Duration => Err);
}
