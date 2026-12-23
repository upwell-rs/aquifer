//! Reading config with a set of formats: `upwell-format` looks a format up by index, and these
//! functions decode with it into the shared tree. Everything dispatches statically through the
//! set's types, with no runtime list of formats.

use super::rejection::observed;
use super::tree::{Narrow, Raw};
use super::{DecodeSet, Format, FormatError, FormatId, FormatSet, IntRange, Key};
use crate::{ConfigValue, ParseError};

/// A set of formats aquifer can read config from: every [`FormatSet`] whose formats decode the
/// config tree. A format joins by implementing `upwell-format`'s [`Format`] and
/// [`Decode`](super::Decode) for every deserializable type; it implements nothing of aquifer's.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a set of config formats",
    label = "a format here does not decode the config tree",
    note = "each format needs `Format` and `impl<T: DeserializeOwned> Decode<T>`"
)]
pub trait ConfigFormats: FormatSet + DecodeSet<Raw> + DecodeSet<Narrow> {}

impl<S: FormatSet + DecodeSet<Raw> + DecodeSet<Narrow>> ConfigFormats for S {}

/// Parses `text` with the format `F` into the normalized tree, parsing `${…}` in every string
/// leaf.
///
/// Text the format cannot read is a [`ParseErrorKind::Syntax`]: where the parser stopped, never
/// the text, which may hold credentials.
///
/// [`ParseErrorKind::Syntax`]: crate::ParseErrorKind::Syntax
pub fn parse<F: Format + ConfigFormats>(text: &str) -> Result<ConfigValue, ParseError> {
    parse_at::<F>(0, text)
}

/// Whether a format of `S` claims `extension` (without the dot; matched exactly).
pub fn claims<S: FormatSet>(extension: &str) -> bool {
    S::find_reader(Key::Extension(extension)).is_some()
}

/// Parses `text` with the format of `S` that reads `extension` files, or `None` when none
/// claims it. That is the first [lenient](Format::LENIENT) claimant, or else the first one: with
/// `Json5` in the set, it reads `.json` files too.
#[must_use = "the document may not have parsed"]
pub fn parse_by_extension<S: ConfigFormats>(
    extension: &str,
    text: &str,
) -> Option<Result<ConfigValue, ParseError>> {
    S::find_reader(Key::Extension(extension)).map(|index| parse_at::<S>(index, text))
}

/// Parses `text` with the first format of `S`, or `None` when the set is empty.
#[must_use = "the document may not have parsed"]
pub fn parse_first<S: ConfigFormats>(text: &str) -> Option<Result<ConfigValue, ParseError>> {
    S::id(0).map(|_| parse_at::<S>(0, text))
}

/// Parses `text` with the first format of `S` whose id is `id`, or `None` when no format of the
/// set has it.
#[must_use = "the document may not have parsed"]
pub fn parse_by_id<S: ConfigFormats>(
    id: FormatId,
    text: &str,
) -> Option<Result<ConfigValue, ParseError>> {
    let index = (0..S::LEN).find(|&index| S::id(index) == Some(id))?;

    Some(parse_at::<S>(index, text))
}

/// The id of the format of `S` that writes `extension` files, or `None` when none claims it:
/// the first claimant that is not [lenient](Format::LENIENT), or else the first one. It may
/// differ from the format [`parse_by_extension`] reads with.
pub fn writer_by_extension<S: FormatSet>(extension: &str) -> Option<FormatId> {
    S::find_writer(Key::Extension(extension)).and_then(S::id)
}

/// The id of the first format of `S`, the one [`parse_first`] parses with, or `None` when the
/// set is empty.
pub fn first_id<S: FormatSet>() -> Option<FormatId> {
    S::id(0)
}

/// Every extension `S` claims, each once, in search order: the set's order, then each format's
/// [`EXTENSIONS`](Format::EXTENSIONS) order.
pub fn extensions<S: FormatSet>() -> Vec<&'static str> {
    let mut claimed = Vec::new();

    for extension in (0..S::LEN).flat_map(S::extensions) {
        if !claimed.contains(extension) {
            claimed.push(*extension);
        }
    }

    claimed
}

/// Parses `text` with the format at `index` of `S`. A format whose [`LIMITS`](Format::LIMITS)
/// hold `i64` integers only reads no larger ones.
fn parse_at<S: ConfigFormats>(index: usize, text: &str) -> Result<ConfigValue, ParseError> {
    let bytes = text.as_bytes();
    let narrow = S::limits(index).is_some_and(|limits| limits.ints == IntRange::I64);
    let (decoded, rejection) = observed(|| {
        if narrow {
            S::decode(index, bytes).map(|narrow: Narrow| narrow.0)
        } else {
            S::decode(index, bytes)
        }
    });

    decoded
        .map_err(|error| with_rejection(error, rejection))?
        .into_value()
}

/// `error`, redacted, with the reason `rejection` when it was the tree that rejected the
/// document. A reason the format gave itself is kept.
fn with_rejection(error: FormatError, rejection: Option<&'static str>) -> ParseError {
    match (error.reason(), rejection) {
        (None, Some(reason)) => error.with_reason(reason).into(),
        _ => error.into(),
    }
}

/// Defines the steps of [`Enabled`], from its tail towards its head. `$earlier` carries the
/// features of the steps already defined. A step is its format ahead of the previous step when
/// an earlier feature is on, the format alone when it is the first one on, and the previous step
/// when its feature is off; with no feature on so far, the step is not defined, and nothing
/// names it. The chain therefore ends in the last enabled format, not in [`Nil`](super::Nil), and the
/// final `Chain` is the last step, or [`Nil`](super::Nil) with no format feature on.
macro_rules! enabled_chain {
    ([$($earlier:literal),*] $prev:ident;) => {
        #[cfg(any($(feature = $earlier),*))]
        type Chain = $prev;
        #[cfg(not(any($(feature = $earlier),*)))]
        type Chain = super::Nil;
    };
    (
        [$($earlier:literal),*] $prev:ident;
        $ident:ident = ($feature:literal, $ty:ty) $(, $($rest:tt)*)?
    ) => {
        #[cfg(all(feature = $feature, any($(feature = $earlier),*)))]
        type $ident = super::Cons<$ty, $prev>;
        #[cfg(all(feature = $feature, not(any($(feature = $earlier),*))))]
        type $ident = $ty;
        #[cfg(all(not(feature = $feature), any($(feature = $earlier),*)))]
        type $ident = $prev;

        enabled_chain!([$($earlier,)* $feature] $ident; $($($rest)*)?);
    };
}

enabled_chain!([] Nil;
    Set1 = ("ron", super::Ron),
    Set2 = ("json5", super::Json5),
    Set3 = ("json", super::Json),
    Set4 = ("sonic-rs", super::SonicJson),
    Set5 = ("yaml", super::Yaml),
    Set6 = ("toml", super::Toml)
);

/// The default format set of aquifer's `ConfigManager` and `Reloader`: every active format
/// feature, in this order: `Toml`, `Yaml`, `SonicJson`, `Json`, `Json5`, `Ron`.
///
/// `.json` files parse with `Json5` when `json5` is on, since it reads everything JSON does and
/// more. Otherwise they parse with `SonicJson`, which precedes `Json`. They are written as strict
/// JSON, by `SonicJson` or `Json`, whenever one of those is on.
///
/// To read one specific format, or a fixed choice of formats, name it instead:
/// `ConfigManager<Toml>`, or a set such as `Cons<Toml, Json>`. Don't rely on `Enabled` for
/// that, since turning on another format feature, possibly through a dependency, changes it.
///
/// Its shape follows the active features: [`Nil`](super::Nil) with none, the format itself with exactly
/// one, and a [`Cons`](super::Cons) list ending in the last format with two or more, such as
/// `Cons<Toml, Yaml>`. So with a single format feature on, `ConfigManager` and
/// `ConfigManager<Toml>` are the same type.
///
/// A set built on it, such as `Cons<MyFormat, Enabled>`, compiles under every combination of
/// features.
pub type Enabled = Chain;
