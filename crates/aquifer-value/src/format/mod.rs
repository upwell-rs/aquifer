//! Config text formats, the static sets they compose into, and the parsing of both into the
//! shared [`ConfigValue`](crate::ConfigValue) tree.
//!
//! The formats and sets are [`upwell_format`]'s, re-exported here. A [`Format`] is a stateless
//! type that decodes text through serde, and several compose into a [`FormatSet`], a type-level
//! list such as `Cons<MyFormat, Enabled>`: the format is a static choice, with no runtime list
//! of formats. The functions here ([`parse_by_extension`] and the rest) read a document with one
//! of a set's formats, parsing `${…}` placeholders in every string leaf so everything
//! downstream is format-agnostic. Each built-in format is behind the feature of the same name.

mod rejection;
mod set;
mod tree;

#[cfg(feature = "json")]
pub use upwell_format::Json;
#[cfg(feature = "json5")]
pub use upwell_format::Json5;
#[cfg(feature = "ron")]
pub use upwell_format::Ron;
#[cfg(feature = "sonic-rs")]
pub use upwell_format::SonicJson;
#[cfg(feature = "toml")]
pub use upwell_format::Toml;
#[cfg(feature = "yaml")]
pub use upwell_format::Yaml;
pub use upwell_format::{
    Cons, Decode, DecodeSet, Format, FormatError, FormatErrorKind, FormatId, FormatSet, IntRange,
    Key, Location, Nil,
};

pub use set::{
    ConfigFormats, Enabled, claims, extensions, first_id, parse, parse_by_extension, parse_by_id,
    parse_first, writer_by_extension,
};
#[doc(hidden)]
pub use tree::Raw;

/// JSON, behind the `json` feature.
#[cfg(feature = "json")]
pub mod json {
    pub use upwell_format::Json;
}

/// JSON5, behind the `json5` feature.
#[cfg(feature = "json5")]
pub mod json5 {
    pub use upwell_format::Json5;
}

/// RON (Rusty Object Notation), behind the `ron` feature.
#[cfg(feature = "ron")]
pub mod ron {
    pub use upwell_format::Ron;
}

/// JSON parsed with SIMD by `sonic-rs`, behind the `sonic-rs` feature.
#[cfg(feature = "sonic-rs")]
pub mod sonic {
    pub use upwell_format::SonicJson;
}

/// TOML, behind the `toml` feature.
#[cfg(feature = "toml")]
pub mod toml {
    pub use upwell_format::Toml;
}

/// YAML, behind the `yaml` feature.
#[cfg(feature = "yaml")]
pub mod yaml {
    pub use upwell_format::Yaml;
}

#[cfg(test)]
mod tests;
