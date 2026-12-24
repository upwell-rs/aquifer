//! Loading and merging configuration files.
//!
//! A [`ConfigManager`] runs a plan that reads config sources, deep-merges them into one tree,
//! and deserializes typed values from property paths. The same type may be read at several
//! paths: `app.db.reader` and `app.db.writer` can both hold a `DbConfig`.

mod base;
mod builder;
mod declared;
mod dirs;
mod discovery;
mod error;
mod include;
mod invalid;
mod overlay;
mod selection;
mod snapshot;
mod source;

use std::any::TypeId;

pub(crate) use base::BaseLayer;
pub use base::Defaults;
pub use builder::ConfigManagerBuilder;
pub use declared::ConfigPath;
pub use dirs::DirectoriesResolver;
pub(crate) use discovery::Discovered;
pub use error::{ConfigError, ConfigErrorKind};
pub use include::IncludeError;
#[cfg(feature = "validate")]
pub use invalid::invalid_from_vetter;
pub use invalid::{Invalid, Violation};
#[cfg(feature = "write")]
pub(crate) use overlay::is_property_path;
pub use overlay::{ConfigOverlay, ConfigOverlayError};
pub use selection::SelectionError;
pub(crate) use snapshot::{ConfigSnapshot, config_with_snapshot, snapshot_matches};

use crate::schema::ValueSchema;
use crate::{Codec, DefaultSpec};

/// Runtime, object-safe access to a config type's [`DefaultSpec`].
///
/// [`Config`] exposes its defaults as the associated `const`
/// [`DEFAULTS`](Config::DEFAULTS), which is unreachable through a trait object (a
/// `const` is not part of the vtable). This companion trait — blanket-implemented for every
/// `Config` — re-exposes that const through a `&self` method, so the spec can be
/// read from a value or a `dyn ConfigDefaults`.
pub trait ConfigDefaults {
    /// This type's field defaults (its [`Config::DEFAULTS`]).
    fn defaults(&self) -> DefaultSpec;
}

impl<T: Config> ConfigDefaults for T {
    fn defaults(&self) -> DefaultSpec {
        T::DEFAULTS
    }
}
pub use source::ConfigManager;
pub(crate) use source::merge_document;

/// A config type: a [`Codec`] with a display name, compile-time defaults and a schema, which
/// the manager binds at a property path.
///
/// `#[derive(Config)]` implements it, and its `Codec`, from the type's fields and its serde
/// attributes. By hand, implement `Codec` (or, with the `serde` feature, use
/// `codec_via_serde!` for a serde type) and name the type:
///
/// ```
/// use aquifer::{Codec, Config, ConfigReader, ConfigValue, Resolve, ResolverChain, TemplateError};
///
/// /// Where the service listens.
/// struct Listen {
///     port: u16,
/// }
///
/// impl Codec for Listen {
///     fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
///         Ok(Self { port: reader.get("port")? })
///     }
/// }
///
/// impl Config for Listen {
///     const NAME: &'static str = "listen";
/// }
///
/// let tree = ConfigValue::Table(vec![("port".to_string(), ConfigValue::Int(8080))]);
///
/// assert_eq!(aquifer::decode::<Listen>(&tree, &ResolverChain::empty())?.port, 8080);
/// # Ok::<(), TemplateError>(())
/// ```
pub trait Config: Codec + Send + Sync + 'static {
    /// A display name for the type, used in reports and error messages.
    const NAME: &'static str;

    /// The type's field defaults: template strings merged *under* the config so they
    /// resolve through the normal `${...}` pipeline (see
    /// [`ConfigManager::get_config`](crate::ConfigManager::get_config)).
    ///
    /// Defaults to [`DefaultSpec::None`](crate::DefaultSpec::None): no field carries a
    /// default. For runtime access through a value or trait object, use
    /// [`ConfigDefaults::defaults`].
    const DEFAULTS: DefaultSpec = DefaultSpec::none();

    /// The type's declared fields, docs, and declaration.
    ///
    /// Defaults to [`ConfigSchema::UNDECLARED`](crate::schema::ConfigSchema::UNDECLARED), in which
    /// case tooling describes the type by [`undeclared_schema`](Self::undeclared_schema)
    /// instead.
    const SCHEMA: crate::schema::ConfigSchema = crate::schema::ConfigSchema::UNDECLARED;

    /// The type's value shape when [`SCHEMA`](Self::SCHEMA) is undeclared.
    ///
    /// [`ValueSchema::Any`] by default. `#[derive(Config)]` traces the type's `Deserialize`
    /// impl; by hand, return `aquifer::schema::trace::<Self>()` (feature `serde`) to do the
    /// same.
    fn undeclared_schema() -> ValueSchema {
        ValueSchema::Any
    }

    /// Checks a decoded value. Every typed read and every reload staging calls it right after
    /// decoding, and a failure is a [`ConfigErrorKind::Invalid`] naming each violation at its
    /// full config path, so a reload that fails it keeps the previous value live.
    ///
    /// Accepts every value by default. With the `validate` feature, `#[derive(Config)]` fills
    /// it from vetter's `#[validate(..)]` rules when the type carries `#[config(validate)]`. A
    /// hand-written impl may override it with any check, recording each violation's path
    /// relative to the value:
    ///
    /// ```
    /// use aquifer::{Codec, Config, ConfigReader, Invalid, Resolve, TemplateError};
    ///
    /// /// A pool whose bounds must be ordered.
    /// struct Pool {
    ///     min: u32,
    ///     max: u32,
    /// }
    ///
    /// impl Codec for Pool {
    ///     fn decode<R: Resolve>(mut reader: ConfigReader<'_, '_, R>) -> Result<Self, TemplateError> {
    ///         Ok(Self { min: reader.get("min")?, max: reader.get("max")? })
    ///     }
    /// }
    ///
    /// impl Config for Pool {
    ///     const NAME: &'static str = "Pool";
    ///
    ///     fn validate(&self) -> Result<(), Invalid> {
    ///         let mut invalid = Invalid::new();
    ///
    ///         if self.min > self.max {
    ///             invalid.push("min", "order", "must not exceed max");
    ///         }
    ///
    ///         invalid.into_result()
    ///     }
    /// }
    ///
    /// assert!(Config::validate(&Pool { min: 1, max: 4 }).is_ok());
    /// assert_eq!(Config::validate(&Pool { min: 9, max: 4 }).unwrap_err().len(), 1);
    /// ```
    fn validate(&self) -> Result<(), Invalid> {
        Ok(())
    }
}

/// A config type registered at a property path, so the manager seeds its defaults into the
/// tree (which lets one path's default reference another as `${a.b.c}`) and tooling can
/// describe it.
#[derive(Clone)]
pub struct ConfigBinding {
    /// The bound type's [`NAME`](Config::NAME).
    pub type_name: &'static str,
    /// The bound type, to recognise a repeated registration.
    pub type_id: TypeId,
    /// The property path the type is bound at.
    pub path: String,
    /// The type's compile-time defaults.
    pub defaults: DefaultSpec,
    /// The bound type's value shape, for tooling.
    pub describe: fn() -> crate::schema::ValueSchema,
}

impl ConfigBinding {
    /// Builds a binding for type `T` at `path`.
    pub fn of<T: Config>(path: impl Into<String>) -> Self {
        Self {
            type_name: T::NAME,
            type_id: TypeId::of::<T>(),
            path: path.into(),
            defaults: T::DEFAULTS,
            describe: crate::schema::config_value_schema::<T>,
        }
    }
}

impl std::fmt::Debug for ConfigBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigBinding")
            .field("type_name", &self.type_name)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}
