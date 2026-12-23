//! Static edit sets: a [`FormatSet`] whose formats all [`Edit`]. Editing recurses through the
//! list's types and compares format ids, so it dispatches statically.

use super::{Edit, Edits};
use crate::format::{Cons, FormatId, FormatSet, Nil};
use crate::write::WriteError;

/// A [`FormatSet`] whose formats all [`Edit`]. The format whose id a write target names edits
/// it.
///
/// [`Nil`], [`Cons`] of editing formats, tuples of up to six and every single [`Edit`] format
/// are edit sets, and so is [`Enabled`](crate::format::Enabled) under every combination of
/// format features, since every built-in format edits.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot write settings back",
    note = "every format of the set must implement `aquifer::format::Edit`; `type Document = Rewrite<Self>` rewrites whole documents with its `Render` impl"
)]
pub trait EditSet: FormatSet {
    /// Applies `edits` to `text` with the format of the set whose id is `format`, or `None`
    /// when no format of the set has that id.
    #[must_use = "the edits may have been refused"]
    fn edit(format: FormatId, text: &str, edits: &Edits) -> Option<Result<String, WriteError>>;
}

impl EditSet for Nil {
    fn edit(_format: FormatId, _text: &str, _edits: &Edits) -> Option<Result<String, WriteError>> {
        None
    }
}

impl<H: Edit, Tl: EditSet> EditSet for Cons<H, Tl> {
    fn edit(format: FormatId, text: &str, edits: &Edits) -> Option<Result<String, WriteError>> {
        if H::ID == format {
            return Some(edits.apply::<H>(text));
        }

        Tl::edit(format, text, edits)
    }
}

/// A single editing format is an edit set of one.
impl<F: Edit> EditSet for F {
    fn edit(format: FormatId, text: &str, edits: &Edits) -> Option<Result<String, WriteError>> {
        <Cons<F, Nil>>::edit(format, text, edits)
    }
}

/// Implements [`EditSet`] for a tuple of editing formats as the [`Cons`] list of them, in tuple
/// order.
macro_rules! tuple_edit_set {
    (($($format:ident),+) => $list:ty) => {
        impl<$($format: Edit),+> EditSet for ($($format,)+) {
            fn edit(format: FormatId, text: &str, edits: &Edits) -> Option<Result<String, WriteError>> {
                <$list>::edit(format, text, edits)
            }
        }
    };
}

tuple_edit_set!((A) => Cons<A, Nil>);
tuple_edit_set!((A, B) => Cons<A, Cons<B, Nil>>);
tuple_edit_set!((A, B, C) => Cons<A, Cons<B, Cons<C, Nil>>>);
tuple_edit_set!((A, B, C, D) => Cons<A, Cons<B, Cons<C, Cons<D, Nil>>>>);
tuple_edit_set!((A, B, C, D, E) => Cons<A, Cons<B, Cons<C, Cons<D, Cons<E, Nil>>>>>);
tuple_edit_set!((A, B, C, D, E, F) => Cons<A, Cons<B, Cons<C, Cons<D, Cons<E, Cons<F, Nil>>>>>>);
