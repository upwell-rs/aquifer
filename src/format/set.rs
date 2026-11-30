//! Static format sets: type-level lists of formats, as in `fast-http-format`.

use std::marker::PhantomData;

use super::{AnyFormat, Format};

/// An ordered, statically known list of formats. Earlier entries win an extension both claim.
pub trait FormatSet: 'static {
    /// Number of formats in the set.
    const LEN: usize;

    /// The format at `index`, which must be below [`LEN`](Self::LEN).
    ///
    /// # Panics
    ///
    /// When `index` is not below [`LEN`](Self::LEN).
    fn format(index: usize) -> AnyFormat;
}

/// The empty set, terminating a [`Cons`] list.
#[derive(Clone, Copy, Debug)]
pub struct Nil;

/// Format `H` followed by the set `Tl`, e.g. `Cons<MyFormat, Enabled>`.
pub struct Cons<H, Tl>(PhantomData<fn() -> (H, Tl)>);

impl FormatSet for Nil {
    const LEN: usize = 0;

    #[track_caller]
    fn format(_index: usize) -> AnyFormat {
        panic!("format index is past the end of the format set");
    }
}

impl<H: Format, Tl: FormatSet> FormatSet for Cons<H, Tl> {
    const LEN: usize = 1 + Tl::LEN;

    #[track_caller]
    fn format(index: usize) -> AnyFormat {
        match index {
            0 => AnyFormat::of::<H>(),
            _ => Tl::format(index - 1),
        }
    }
}

/// Implements [`FormatSet`] for a tuple of formats, listed in tuple order.
macro_rules! tuple_set {
    ($len:literal; $($format:ident: $index:tt),+) => {
        impl<$($format: Format),+> FormatSet for ($($format,)+) {
            const LEN: usize = $len;

            #[track_caller]
            fn format(index: usize) -> AnyFormat {
                match index {
                    $($index => AnyFormat::of::<$format>(),)+
                    _ => Nil::format(index),
                }
            }
        }
    };
}

tuple_set!(1; A: 0);
tuple_set!(2; A: 0, B: 1);
tuple_set!(3; A: 0, B: 1, C: 2);
tuple_set!(4; A: 0, B: 1, C: 2, D: 3);
tuple_set!(5; A: 0, B: 1, C: 2, D: 3, E: 4);
tuple_set!(6; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5);
