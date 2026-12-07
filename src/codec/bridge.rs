//! The serde bridge (feature `serde`): [`Serde<T>`] for any `Deserialize` type and
//! [`codec_via_serde!`](crate::codec_via_serde) for your own.

use serde::de::DeserializeOwned;

use super::{Codec, ConfigReader};
use crate::error::TemplateError;
use crate::resolve::Resolve;

/// Reads a `T` through its serde `Deserialize` impl.
///
/// The route for a type you cannot implement [`Codec`] for, such as one from another crate:
/// the orphan rule forbids `impl Codec for url::Url` outside aquifer and `url`, but
/// `Serde<url::Url>` is aquifer's own. It works at the top level and inside a hand-written
/// codec, and reads exactly as [`ConfigReader::serde`] does, sharing the read's budgets.
///
/// For a type of your own, [`codec_via_serde!`](crate::codec_via_serde) implements `Codec`
/// directly, so no wrapper is needed.
///
/// ```
/// use std::collections::HashMap;
///
/// use aquifer::{ConfigValue, MapResolver, ResolverChain, Serde, decode};
///
/// /// A type from another crate: only `Deserialize`.
/// #[derive(Debug, PartialEq, serde::Deserialize)]
/// struct Endpoint {
///     host: String,
///     port: u16,
/// }
///
/// let tree = ConfigValue::Table(vec![
///     ("host".to_string(), ConfigValue::parsed_str("localhost")?),
///     ("port".to_string(), ConfigValue::parsed_str("${PORT}")?),
/// ]);
/// let env = HashMap::from([("PORT".to_string(), "8080".to_string())]);
/// let resolvers = ResolverChain(vec![Box::new(MapResolver(env))]);
///
/// let Serde(endpoint) = decode::<Serde<Endpoint>>(&tree, &resolvers)?;
///
/// assert_eq!(endpoint, Endpoint { host: "localhost".to_string(), port: 8080 });
/// # Ok::<(), aquifer::TemplateError>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Serde<T>(pub T);

impl<T: DeserializeOwned> Codec for Serde<T> {
    fn decode<R: Resolve>(reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
        reader.serde().map(Serde)
    }
}

/// Implements [`Codec`](crate::Codec) for each listed type by reading it through its serde
/// `Deserialize` impl, with [`ConfigReader::serde`](crate::ConfigReader::serde) (feature
/// `serde`).
///
/// For your own types; a type from another crate is read through [`Serde<T>`](crate::Serde)
/// instead. `#[derive(Config)]` already implements `Codec` this way. A hand-written
/// [`Config`](trait@crate::Config) over a serde type that declares no schema can keep the
/// traced shape by returning [`trace`](crate::schema::trace) from
/// [`undeclared_schema`](crate::Config::undeclared_schema):
///
/// ```
/// use aquifer::schema::{ValueSchema, trace};
/// use aquifer::{Config, ConfigValue, ResolverChain, decode};
///
/// #[derive(Debug, PartialEq, serde::Deserialize)]
/// struct Retry {
///     attempts: u32,
/// }
///
/// #[derive(Debug, PartialEq, serde::Deserialize)]
/// enum Mode {
///     Fast,
///     Safe,
/// }
///
/// aquifer::codec_via_serde!(Retry, Mode);
///
/// impl Config for Retry {
///     const NAME: &'static str = "retry";
///
///     fn undeclared_schema() -> ValueSchema {
///         trace::<Self>()
///     }
/// }
///
/// let tree = ConfigValue::Table(vec![("attempts".to_string(), ConfigValue::Int(3))]);
///
/// assert_eq!(decode::<Retry>(&tree, &ResolverChain::empty())?, Retry { attempts: 3 });
/// assert_eq!(decode::<Mode>(&ConfigValue::parsed_str("Safe")?, &ResolverChain::empty())?, Mode::Safe);
/// # Ok::<(), aquifer::TemplateError>(())
/// ```
///
/// With the `serde-blanket` feature every `Deserialize` type is already a `Codec`, so the macro
/// implements nothing and only checks that each type is one. A crate that uses it keeps
/// compiling when another crate in the build turns the blanket on.
#[cfg(not(feature = "serde-blanket"))]
#[macro_export]
macro_rules! codec_via_serde {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl $crate::Codec for $ty {
                fn decode<R: $crate::Resolve>(
                    reader: $crate::ConfigReader<'_, '_, R>,
                ) -> ::core::result::Result<Self, $crate::TemplateError> {
                    reader.serde()
                }
            }
        )+
    };
}

/// Implements [`Codec`](crate::Codec) for each listed type by reading it through its serde
/// `Deserialize` impl (feature `serde`). With `serde-blanket`, as here, the blanket impl
/// already does, so this only checks that each type is a `Codec`.
#[cfg(feature = "serde-blanket")]
#[macro_export]
macro_rules! codec_via_serde {
    ($($ty:ty),+ $(,)?) => {
        const _: () = {
            const fn assert_codec<T: $crate::Codec>() {}

            $(assert_codec::<$ty>();)+
        };
    };
}
