//! Static format sets: type-level lists of formats, as in `fast-http-format`. Every lookup
//! recurses through the list's types, so parsing dispatches statically, with no runtime list
//! of formats.

use std::marker::PhantomData;

use super::{Format, FormatId};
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

    /// Parses `text` with the first format of the set whose [`ID`](Format::ID) is `id`, or
    /// `None` when no format of the set has it: how a file is read again by the format a
    /// write target names.
    fn parse_by_id(id: FormatId, text: &str) -> Option<Result<ConfigValue, TemplateError>>;

    /// The id of the first format that claims `extension`, the one
    /// [`parse_by_extension`](Self::parse_by_extension) parses with, or `None` when none does.
    fn id_by_extension(extension: &str) -> Option<FormatId>;

    /// The id of the set's first format, the one [`parse_first`](Self::parse_first) parses
    /// with, or `None` when the set is empty.
    fn first_id() -> Option<FormatId>;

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

    fn parse_by_id(_id: FormatId, _text: &str) -> Option<Result<ConfigValue, TemplateError>> {
        None
    }

    fn id_by_extension(_extension: &str) -> Option<FormatId> {
        None
    }

    fn first_id() -> Option<FormatId> {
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

    fn parse_by_id(id: FormatId, text: &str) -> Option<Result<ConfigValue, TemplateError>> {
        if H::ID == id {
            return Some(H::parse(text));
        }

        Tl::parse_by_id(id, text)
    }

    fn id_by_extension(extension: &str) -> Option<FormatId> {
        if H::EXTENSIONS.contains(&extension) {
            return Some(H::ID);
        }

        Tl::id_by_extension(extension)
    }

    fn first_id() -> Option<FormatId> {
        Some(H::ID)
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

    fn parse_by_id(id: FormatId, text: &str) -> Option<Result<ConfigValue, TemplateError>> {
        <Cons<F, Nil>>::parse_by_id(id, text)
    }

    fn id_by_extension(extension: &str) -> Option<FormatId> {
        <Cons<F, Nil>>::id_by_extension(extension)
    }

    fn first_id() -> Option<FormatId> {
        <Cons<F, Nil>>::first_id()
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

            fn parse_by_id(id: FormatId, text: &str) -> Option<Result<ConfigValue, TemplateError>> {
                <$list>::parse_by_id(id, text)
            }

            fn id_by_extension(extension: &str) -> Option<FormatId> {
                <$list>::id_by_extension(extension)
            }

            fn first_id() -> Option<FormatId> {
                <$list>::first_id()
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

/// Defines the steps of [`Enabled`], from its tail towards its head. `$earlier` carries the
/// features of the steps already defined. A step is its format ahead of the previous step when
/// an earlier feature is on, the format alone when it is the first one on, and the previous step
/// when its feature is off; with no feature on so far, the step is not defined, and nothing
/// names it. The chain therefore ends in the last enabled format, not in [`Nil`], and the
/// final `Chain` is the last step, or [`Nil`] with no format feature on.
macro_rules! enabled_chain {
    ([$($earlier:literal),*] $prev:ident;) => {
        #[cfg(any($(feature = $earlier),*))]
        type Chain = $prev;
        #[cfg(not(any($(feature = $earlier),*)))]
        type Chain = Nil;
    };
    (
        [$($earlier:literal),*] $prev:ident;
        $ident:ident = ($feature:literal, $ty:ty) $(, $($rest:tt)*)?
    ) => {
        #[cfg(all(feature = $feature, any($(feature = $earlier),*)))]
        type $ident = Cons<$ty, $prev>;
        #[cfg(all(feature = $feature, not(any($(feature = $earlier),*))))]
        type $ident = $ty;
        #[cfg(all(not(feature = $feature), any($(feature = $earlier),*)))]
        type $ident = $prev;

        enabled_chain!([$($earlier,)* $feature] $ident; $($($rest)*)?);
    };
}

enabled_chain!([] Nil;
    Set1 = ("ron", super::ron::Ron),
    Set2 = ("json5", super::json5::Json5),
    Set3 = ("json", super::json::Json),
    Set4 = ("sonic-rs", super::sonic::SonicJson),
    Set5 = ("yaml", super::yaml::Yaml),
    Set6 = ("toml", super::toml::Toml)
);

/// The default format set of [`ConfigManager`](crate::ConfigManager) and
/// [`Reloader`](crate::Reloader): every active format feature, in this order: `Toml`, `Yaml`,
/// `SonicJson`, `Json`, `Json5`, `Ron`.
///
/// `SonicJson` precedes `Json`, so with both `sonic-rs` and `json` on, `.json` files parse
/// with `sonic-rs`.
///
/// To read one specific format, or a fixed choice of formats, name it instead:
/// `ConfigManager<Toml>`, or a set such as `Cons<Toml, Json>`. Don't rely on `Enabled` for
/// that, since turning on another format feature, possibly through a dependency, changes it.
///
/// Its shape follows the active features: [`Nil`] with none, the format itself with exactly
/// one, and a [`Cons`] list ending in the last format with two or more, such as
/// `Cons<Toml, Yaml>`. So with a single format feature on, `ConfigManager` and
/// `ConfigManager<Toml>` are the same type.
///
/// A set built on it, such as `Cons<MyFormat, Enabled>`, compiles under every combination of
/// features.
pub type Enabled = Chain;
