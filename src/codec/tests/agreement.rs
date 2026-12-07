//! The agreement table: every built-in `Codec` decodes a node exactly as its serde impl does
//! through `ValueDeserializer`, with the same value, the same error (kind and path) and the
//! same placeholders resolved.
//!
//! That agreement is what lets `serde-blanket` compile the built-in impls out without changing
//! a read. Under the blanket the native side of each row is the blanket impl, so the table
//! checks that it routes every type through serde with the same budgets and still meets each
//! row's expected outcome; the comparison with the built-in impls runs without it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Debug;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::path::PathBuf;
use std::time::Duration;

use serde::de::DeserializeOwned;

use super::{arr, float, int, read, s, table};
use crate::{Codec, ConfigValue, Secret, TemplateError};

/// What both reads must produce for a case. `Either` is for sweeps of one input list across
/// several types, where agreement is the point and the outcome varies by type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Outcome {
    Ok,
    Err,
    Either,
}

/// Decodes `node` natively and through serde, and asserts the two agree on the value (after
/// `project`), on the error and on the placeholders resolved, and that the outcome is
/// `expected`.
fn check<T, P>(node: &ConfigValue, expected: Outcome, case: &str, project: impl Fn(T) -> P)
where
    T: Codec + DeserializeOwned,
    P: PartialEq + Debug,
{
    let (native, native_resolved) = read(node, T::decode);
    let (serde, serde_resolved) = read(node, |reader| reader.serde::<T>());

    let outcome = compare(native, serde, case, project);

    assert_eq!(
        native_resolved, serde_resolved,
        "{case}: resolved placeholders differ"
    );

    if expected != Outcome::Either {
        assert_eq!(outcome, expected, "{case}: unexpected outcome");
    }
}

/// Asserts that a native and a serde read agree on the value (after `project`) or on the
/// error, and returns which of the two it was.
pub(super) fn compare<T, P>(
    native: Result<T, TemplateError>,
    serde: Result<T, TemplateError>,
    case: &str,
    project: impl Fn(T) -> P,
) -> Outcome
where
    P: PartialEq + Debug,
{
    match (native, serde) {
        (Ok(native), Ok(serde)) => {
            assert_eq!(project(native), project(serde), "{case}: values differ");

            Outcome::Ok
        }

        (Err(native), Err(serde)) => {
            assert_eq!(
                format!("{native:?}"),
                format!("{serde:?}"),
                "{case}: errors differ"
            );
            assert_eq!(
                native.to_string(),
                serde.to_string(),
                "{case}: messages differ"
            );

            Outcome::Err
        }

        (native, serde) => panic!(
            "{case}: native {} but serde {}",
            if native.is_ok() {
                "succeeded"
            } else {
                "failed"
            },
            if serde.is_ok() { "succeeded" } else { "failed" },
        ),
    }
}

/// `agree!(Type { ok: node, err: node, .. })` checks each case for `Type`;
/// `agree!(Type => projection; { .. })` compares projected values, for types without
/// `PartialEq`.
macro_rules! agree {
    (@outcome ok) => { Outcome::Ok };
    (@outcome err) => { Outcome::Err };
    (@outcome either) => { Outcome::Either };
    ($ty:ty => $project:expr; { $($outcome:ident: $node:expr),+ $(,)? }) => {{
        let project = $project;

        $(
            check::<$ty, _>(
                &$node,
                agree!(@outcome $outcome),
                concat!(stringify!($ty), " from ", stringify!($node)),
                &project,
            );
        )+
    }};
    ($ty:ty { $($cases:tt)+ }) => {
        agree!($ty => std::convert::identity; { $($cases)+ })
    };
}

/// One list of integer inputs, checked for agreement against every integer type.
macro_rules! sweep_ints {
    ($($ty:ty),+) => {
        $(
            agree!($ty {
                either: int(0),
                either: int(-1),
                either: int(127),
                either: int(300),
                either: int(70_000),
                either: int(5_000_000_000),
                either: int(i128::MAX),
                either: int(i128::MIN),
                either: s("${PORT}"),
                either: s("${NEG}"),
                either: s("${BIG}"),
                either: s("42"),
                either: s("1.5"),
                either: s("${PORT}${PORT}"),
                either: s("${app.port}"),
                either: float(1.0),
                either: ConfigValue::Bool(true),
                either: ConfigValue::Null,
            });
        )+
    };
}

#[test]
fn booleans_and_chars_agree() {
    agree!(bool {
        ok: ConfigValue::Bool(true),
        ok: s("false"),
        ok: s("${FLAG}"),
        err: s("yes"),
        err: s("${FLAG}${FLAG}"),
        err: s("${MISSING}"),
        err: s("${cycle.a}"),
        err: int(1),
        err: ConfigValue::Null,
    });
    agree!(char {
        ok: s("x"),
        ok: s("${CH}"),
        err: s("xy"),
        err: s("${EMPTY}"),
        err: int(1),
    });
}

#[test]
fn integers_agree_and_narrow_with_out_of_range() {
    agree!(u8 {
        ok: int(255),
        ok: s("${UNSET_BYTE:7}"),
        err: int(256),
        err: s("${BIG}"),
        err: s("${NEG}"),
    });
    agree!(i8 {
        ok: int(-128),
        ok: s("${NEG}"),
        err: int(128),
        err: s("abc"),
    });
    agree!(u16 {
        ok: s("${PORT}"),
        ok: s("${app.port}"),
        ok: s("${UNSET_PORT:7}"),
        err: s("${app.list}"),
        err: s("${PORT}0"),
        err: s("${deep.k0}"),
    });
    sweep_ints!(
        i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
    );
}

#[test]
fn floats_agree() {
    agree!(f64 {
        ok: float(1.5),
        ok: int(2),
        ok: s("${PI}"),
        ok: s("3"),
        err: s("${PI}${PI}"),
        err: s("pi"),
        err: ConfigValue::Bool(true),
        err: ConfigValue::Null,
    });
    agree!(f32 {
        ok: float(1.5),
        ok: s("${PI}"),
        ok: s("1e400"),
        err: s("${NAME}"),
    });
}

#[test]
fn strings_and_paths_agree() {
    agree!(String {
        ok: s("plain"),
        ok: s("${NAME}"),
        ok: s("${HOST:localhost}:${PORT}"),
        ok: s("${app.name}"),
        ok: s("${EMPTY}"),
        err: s("${MISSING}"),
        err: s("${app.list}"),
        err: int(1),
        err: ConfigValue::Null,
        err: arr([s("a")]),
    });
    agree!(Box<str> {
        ok: s("${NAME}/x"),
        err: float(1.0),
    });
    agree!(PathBuf {
        ok: s("/etc/${NAME}"),
        err: table([]),
    });
}

#[test]
fn wrappers_agree() {
    agree!(Option<u16> {
        ok: ConfigValue::Null,
        ok: int(1),
        ok: s("${PORT}"),
        err: s("x"),
        err: int(-1),
    });
    agree!(Option<String> {
        ok: ConfigValue::Null,
        ok: s("${NAME}"),
    });
    agree!(Box<u8> {
        ok: int(1),
        err: int(300),
    });
    agree!(Secret<u16> => |secret: Secret<u16>| secret.into_exposed(); {
        ok: s("${PORT}"),
        err: s("${NAME}"),
    });
}

#[test]
fn sequences_agree_with_element_paths() {
    agree!(Vec<u8> {
        ok: arr([]),
        ok: arr([int(1), s("2")]),
        err: arr([int(1), int(300)]),
        err: arr([int(1), s("${NEG}")]),
        err: s("${PORT}"),
        err: table([]),
    });
    agree!(VecDeque<String> {
        ok: arr([s("${NAME}"), s("b")]),
        err: arr([s("a"), int(1)]),
    });
    agree!(BTreeSet<u16> {
        ok: arr([int(2), int(1), int(2)]),
        err: arr([int(-2)]),
    });
    agree!(HashSet<u16> {
        ok: arr([int(2), s("${PORT}")]),
        err: ConfigValue::Null,
    });
    agree!(Vec<Vec<bool>> {
        ok: arr([arr([s("true")]), arr([])]),
        err: arr([arr([]), arr([ConfigValue::Bool(true), s("no")])]),
    });
}

#[test]
fn maps_agree_with_entry_paths() {
    agree!(BTreeMap<String, u8> {
        ok: table([]),
        ok: table([("a", int(1)), ("b", s("${UNSET_PORT:7}"))]),
        ok: table([("a", int(1)), ("a", int(2))]),
        err: table([("a", int(300))]),
        err: arr([]),
    });
    agree!(HashMap<String, Vec<u8>> {
        ok: table([("a", arr([int(1)]))]),
        err: table([("a", arr([int(1), int(300)]))]),
    });
    agree!(BTreeMap<String, BTreeMap<String, String>> {
        ok: table([("outer", table([("inner", s("${NAME}"))]))]),
        err: table([("outer", table([("inner", s("${MISSING}"))]))]),
        err: table([("outer", table([("inner", int(1))]))]),
    });
}

#[test]
fn tuples_agree_on_short_and_long_arrays() {
    agree!((u8,) {
        ok: arr([int(1)]),
        ok: arr([int(1), int(2)]),
        err: arr([]),
        err: s("1"),
    });
    agree!((u8, String) {
        ok: arr([int(1), s("${NAME}")]),
        err: arr([int(1)]),
        err: arr([s("x"), int(1)]),
    });
    agree!((u8, u8, u8) {
        ok: arr([int(1), int(2), int(3)]),
        err: arr([int(1), int(2)]),
    });
    agree!((u8, u8, u8, u8) {
        ok: arr([int(1), int(2), int(3), int(4)]),
        err: arr([int(1), int(2), int(3)]),
    });
    agree!((u8, u8, u8, u8, u8) {
        ok: arr([int(1), int(2), int(3), int(4), int(5)]),
        err: arr([int(1), int(2), int(3), int(4)]),
    });
    agree!((u8, u8, u8, u8, u8, String) {
        ok: arr([int(1), int(2), int(3), int(4), int(5), s("${NAME}")]),
        err: arr([int(1), int(2), int(3), int(4), int(5)]),
        err: arr([int(1), int(2), int(3), int(4), int(5), int(6)]),
    });
}

#[test]
fn types_bridged_through_serde_read_as_before() {
    agree!(Duration {
        ok: table([("secs", int(1)), ("nanos", s("${UNSET_NANOS:5}"))]),
        err: s("1s"),
    });
    agree!(IpAddr {
        ok: s("127.0.0.1"),
        ok: s("${IP}"),
        err: s("${NAME}"),
    });
    agree!(Ipv4Addr {
        ok: s("10.0.0.1"),
        err: s("::1")
    });
    agree!(Ipv6Addr {
        ok: s("${IP}"),
        err: s("10.0.0.1")
    });
    agree!(SocketAddr {
        ok: s("127.0.0.1:${PORT}"),
        err: s("127.0.0.1")
    });
    agree!(SocketAddrV4 {
        ok: s("10.0.0.1:80"),
        err: s("[::1]:80")
    });
    agree!(SocketAddrV6 {
        ok: s("[${IP}]:80"),
        err: s("10.0.0.1:80")
    });
}

#[test]
fn budgets_and_cycles_agree() {
    let many_lookups = ConfigValue::Array(vec![s("${NAME}"); 4_097]);
    let large_output = ConfigValue::Array(vec![s(&"x".repeat(600_000)); 2]);

    agree!(Vec<String> {
        ok: arr([s("${deep.k10}")]),
        err: many_lookups,
        err: large_output,
    });
    agree!(String {
        err: s("${deep.k0}"),
        err: s("${cycle.a}"),
    });
}
