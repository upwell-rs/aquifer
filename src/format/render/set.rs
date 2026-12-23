//! Static render sets: a [`FormatSet`] whose formats all [`Render`]. Rendering by extension
//! recurses through the list's types to the format that writes the extension, so it dispatches
//! statically.

use super::RenderError;
use crate::ConfigValue;
use crate::format::{Cons, FormatSet, Key, Nil, Render};

/// A [`FormatSet`] whose formats all [`Render`], so it writes a tree back as well as reading
/// one. The format that [writes](crate::format::writer_by_extension) an extension renders it:
/// the first claimant that is not [lenient](crate::format::Format::LENIENT), or else the first
/// one.
///
/// [`Nil`], [`Cons`] of rendering formats, tuples of up to six and every single [`Render`]
/// format are render sets, and so is [`Enabled`](crate::format::Enabled) under every
/// combination of format features, since every built-in format renders.
pub trait RenderSet: FormatSet {
    /// Renders `value` with the format of the set that writes `extension` files (without the
    /// dot; matched exactly), or `None` when none claims it.
    #[must_use = "the value may not have rendered"]
    fn render_by_extension(
        extension: &str,
        value: &ConfigValue,
    ) -> Option<Result<String, RenderError>>;
}

impl RenderSet for Nil {
    fn render_by_extension(
        _extension: &str,
        _value: &ConfigValue,
    ) -> Option<Result<String, RenderError>> {
        None
    }
}

impl<H: Render, Tl: RenderSet> RenderSet for Cons<H, Tl> {
    fn render_by_extension(
        extension: &str,
        value: &ConfigValue,
    ) -> Option<Result<String, RenderError>> {
        if Self::find_writer(Key::Extension(extension)) == Some(0) {
            return Some(H::render(value));
        }

        Tl::render_by_extension(extension, value)
    }
}

/// A single rendering format is a render set of one.
impl<F: Render> RenderSet for F {
    fn render_by_extension(
        extension: &str,
        value: &ConfigValue,
    ) -> Option<Result<String, RenderError>> {
        <Cons<F, Nil>>::render_by_extension(extension, value)
    }
}

/// Implements [`RenderSet`] for a tuple of rendering formats as the [`Cons`] list of them, in
/// tuple order.
macro_rules! tuple_render_set {
    (($($format:ident),+) => $list:ty) => {
        impl<$($format: Render),+> RenderSet for ($($format,)+) {
            fn render_by_extension(extension: &str, value: &ConfigValue) -> Option<Result<String, RenderError>> {
                <$list>::render_by_extension(extension, value)
            }
        }
    };
}

tuple_render_set!((A) => Cons<A, Nil>);
tuple_render_set!((A, B) => Cons<A, Cons<B, Nil>>);
tuple_render_set!((A, B, C) => Cons<A, Cons<B, Cons<C, Nil>>>);
tuple_render_set!((A, B, C, D) => Cons<A, Cons<B, Cons<C, Cons<D, Nil>>>>);
tuple_render_set!((A, B, C, D, E) => Cons<A, Cons<B, Cons<C, Cons<D, Cons<E, Nil>>>>>);
tuple_render_set!((A, B, C, D, E, F) => Cons<A, Cons<B, Cons<C, Cons<D, Cons<E, Cons<F, Nil>>>>>>);
