//! Static format sets: type-level lists of formats, as in `fast-http-format`. Every lookup
//! recurses through the list's types, so parsing dispatches statically, with no runtime list
//! of formats.

use std::marker::PhantomData;

use super::Format;
use crate::{ConfigValue, TemplateError};

/// An ordered, statically known list of formats. An earlier format wins an extension that a
/// later one also claims.
///
/// [`Nil`], [`Cons`], tuples of up to six formats and every single [`Format`] are sets, so
/// `ConfigManager<Toml>` reads TOML alone and `Cons<MyFormat, Enabled>` puts a custom format
/// ahead of the built-in ones.
pub trait FormatSet: 'static {
    /// Number of formats in the set.
    const LEN: usize;

    /// Whether a format of the set claims `extension` (without the dot; matched exactly).
    fn claims(extension: &str) -> bool;

    /// Parses `text` with the first format that claims `extension`, or `None` when none
    /// does.
    fn parse_by_extension(
        extension: &str,
        text: &str,
    ) -> Option<Result<ConfigValue, TemplateError>>;

    /// Parses `text` with the set's first format, or `None` when the set is empty.
    fn parse_first(text: &str) -> Option<Result<ConfigValue, TemplateError>>;

    /// Appends each extension the set claims to `claimed`, in search order: the set's order,
    /// then each format's [`EXTENSIONS`](Format::EXTENSIONS) order, skipping an extension
    /// already in `claimed`.
    fn claim(claimed: &mut Vec<&'static str>);

    /// Every extension the set claims, each once, in search order.
    fn extensions() -> Vec<&'static str> {
        let mut claimed = Vec::new();

        Self::claim(&mut claimed);

        claimed
    }
}

/// The empty set, terminating a [`Cons`] list.
#[derive(Clone, Copy, Debug)]
pub struct Nil;

/// Format `H` followed by the set `Tl`, e.g. `Cons<MyFormat, Enabled>`.
pub struct Cons<H, Tl>(PhantomData<fn() -> (H, Tl)>);

impl FormatSet for Nil {
    const LEN: usize = 0;

    fn claims(_extension: &str) -> bool {
        false
    }

    fn parse_by_extension(
        _extension: &str,
        _text: &str,
    ) -> Option<Result<ConfigValue, TemplateError>> {
        None
    }

    fn parse_first(_text: &str) -> Option<Result<ConfigValue, TemplateError>> {
        None
    }

    fn claim(_claimed: &mut Vec<&'static str>) {}
}

impl<H: Format, Tl: FormatSet> FormatSet for Cons<H, Tl> {
    const LEN: usize = 1 + Tl::LEN;

    fn claims(extension: &str) -> bool {
        H::EXTENSIONS.contains(&extension) || Tl::claims(extension)
    }

    fn parse_by_extension(
        extension: &str,
        text: &str,
    ) -> Option<Result<ConfigValue, TemplateError>> {
        if H::EXTENSIONS.contains(&extension) {
            return Some(H::parse(text));
        }

        Tl::parse_by_extension(extension, text)
    }

    fn parse_first(text: &str) -> Option<Result<ConfigValue, TemplateError>> {
        Some(H::parse(text))
    }

    fn claim(claimed: &mut Vec<&'static str>) {
        for extension in H::EXTENSIONS {
            if !claimed.contains(extension) {
                claimed.push(extension);
            }
        }

        Tl::claim(claimed);
    }
}

/// A single format is a set of one.
impl<F: Format> FormatSet for F {
    const LEN: usize = 1;

    fn claims(extension: &str) -> bool {
        <Cons<F, Nil>>::claims(extension)
    }

    fn parse_by_extension(
        extension: &str,
        text: &str,
    ) -> Option<Result<ConfigValue, TemplateError>> {
        <Cons<F, Nil>>::parse_by_extension(extension, text)
    }

    fn parse_first(text: &str) -> Option<Result<ConfigValue, TemplateError>> {
        <Cons<F, Nil>>::parse_first(text)
    }

    fn claim(claimed: &mut Vec<&'static str>) {
        <Cons<F, Nil>>::claim(claimed);
    }
}

/// Implements [`FormatSet`] for a tuple of formats as the [`Cons`] list of them, in tuple
/// order.
macro_rules! tuple_set {
    ($len:literal; ($($format:ident),+) => $list:ty) => {
        impl<$($format: Format),+> FormatSet for ($($format,)+) {
            const LEN: usize = $len;

            fn claims(extension: &str) -> bool {
                <$list>::claims(extension)
            }

            fn parse_by_extension(extension: &str, text: &str) -> Option<Result<ConfigValue, TemplateError>> {
                <$list>::parse_by_extension(extension, text)
            }

            fn parse_first(text: &str) -> Option<Result<ConfigValue, TemplateError>> {
                <$list>::parse_first(text)
            }

            fn claim(claimed: &mut Vec<&'static str>) {
                <$list>::claim(claimed);
            }
        }
    };
}

tuple_set!(1; (A) => Cons<A, Nil>);
tuple_set!(2; (A, B) => Cons<A, Cons<B, Nil>>);
tuple_set!(3; (A, B, C) => Cons<A, Cons<B, Cons<C, Nil>>>);
tuple_set!(4; (A, B, C, D) => Cons<A, Cons<B, Cons<C, Cons<D, Nil>>>>);
tuple_set!(5; (A, B, C, D, E) => Cons<A, Cons<B, Cons<C, Cons<D, Cons<E, Nil>>>>>);
tuple_set!(6; (A, B, C, D, E, F) => Cons<A, Cons<B, Cons<C, Cons<D, Cons<E, Cons<F, Nil>>>>>>);

/// Defines `$ident` as `$ty` ahead of `$prev` when feature `$feature` is on, else as `$prev`.
macro_rules! impl_set {
    ($ident:ident = ($feature:literal, $ty:ty); prev = $prev:ty) => {
        #[cfg(feature = $feature)]
        type $ident = Cons<$ty, $prev>;
        #[cfg(not(feature = $feature))]
        type $ident = $prev;
    };
}

type Set0 = Nil;

impl_set!(Set1 = ("ron", super::ron::Ron); prev = Set0);
impl_set!(Set2 = ("json5", super::json5::Json5); prev = Set1);
impl_set!(Set3 = ("json", super::json::Json); prev = Set2);
impl_set!(Set4 = ("sonic-rs", super::sonic::SonicJson); prev = Set3);
impl_set!(Set5 = ("yaml", super::yaml::Yaml); prev = Set4);
impl_set!(Set6 = ("toml", super::toml::Toml); prev = Set5);

/// Every built-in format whose feature is enabled, in this order: `Toml`, `Yaml`, `SonicJson`,
/// `Json`, `Json5`, `Ron`. The default set of [`ConfigManager`](crate::ConfigManager) and
/// [`Reloader`](crate::Reloader).
///
/// `SonicJson` precedes `Json`, so with both `sonic-rs` and `json` on, `.json` files parse
/// with `sonic-rs`.
///
/// It grows when a format feature turns on, and is [`Nil`] with none, so a set built on it,
/// such as `Cons<MyFormat, Enabled>`, compiles under every combination of features. With one
/// format feature on, it is that format ahead of [`Nil`], such as `Cons<Toml, Nil>`, which
/// reads exactly what `Toml` reads.
pub type Enabled = Set6;
