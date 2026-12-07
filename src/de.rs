use serde::de::{self, DeserializeOwned, Visitor};

use crate::codec::ConfigReader;
use crate::error::TemplateError;
use crate::resolve::{Resolve, ResolveCtx, ResolvedDependency, ResolverChain, render_str};
use crate::value::ConfigValue;

mod access;

use access::{EnumWalk, MapWalk, SeqWalk};

/// Deserializes `T` from a [`ConfigValue`] tree, resolving placeholders through the
/// resolver chain.
///
/// Pure and re-runnable: it performs no I/O beyond what the resolvers do and never
/// mutates the tree, so a hot-reload is simply "build a fresh tree and call this
/// again".
pub fn from_value<T: DeserializeOwned>(
    root: &ConfigValue,
    resolvers: &ResolverChain,
) -> Result<T, TemplateError> {
    from_value_in(root, root, resolvers)
}

/// Like [`from_value`], but deserializes `value` (typically a subtree) while
/// resolving placeholders against `root` (the full tree).
///
/// Property-path placeholders such as `${app.server.port}` are absolute paths from
/// the root, so deserializing the `app.server` subtree must still resolve them
/// against the whole config — not the subtree, where that path does not exist.
pub fn from_value_in<T: DeserializeOwned>(
    root: &ConfigValue,
    value: &ConfigValue,
    resolvers: &ResolverChain,
) -> Result<T, TemplateError> {
    from_value_in_with_dependencies(root, value, resolvers).map(|(value, _)| value)
}

/// Deserializes a value and returns the placeholder results observed by that exact
/// pass. Reload uses this to keep its committed dependency fingerprint synchronized
/// with the `T` it publishes, even for stateful resolvers.
pub(crate) fn from_value_in_with_dependencies<T: DeserializeOwned>(
    root: &ConfigValue,
    value: &ConfigValue,
    resolvers: &ResolverChain,
) -> Result<(T, Vec<ResolvedDependency>), TemplateError> {
    let mut ctx = ResolveCtx::new(root, resolvers);

    let value = ConfigReader::new(value, &mut ctx).serde::<T>()?;

    Ok((value, ctx.into_resolved_dependencies()))
}

/// A serde `Deserializer` over a single `ConfigValue` node, built on a [`ConfigReader`] and
/// sharing its [`ResolveCtx`], so a value read partly natively and partly through serde keeps
/// one set of budgets. [`ConfigReader::serde`] is the way in.
///
/// Scalar coercion is chosen by *which* `deserialize_*` method the target type calls:
/// a full `${...}` placeholder defers its type to that method, while a templated leaf
/// can only ever satisfy `deserialize_str`. The reader's coercion rules are the ones applied,
/// so a native [`Codec`](crate::Codec) and serde read a scalar the same way.
pub struct ValueDeserializer<'cfg, 'ctx, R> {
    reader: ConfigReader<'cfg, 'ctx, R>,
}

impl<'cfg, 'ctx, R: Resolve> ValueDeserializer<'cfg, 'ctx, R> {
    pub(crate) fn new(reader: ConfigReader<'cfg, 'ctx, R>) -> Self {
        Self { reader }
    }
}

impl<'cfg, 'ctx, R: Resolve> ConfigReader<'cfg, 'ctx, R> {
    /// Reads the node through `T`'s serde `Deserialize` impl, sharing this read's
    /// [`ResolveCtx`]: its budgets, cycle detection and record of resolved placeholders.
    pub fn serde<T: DeserializeOwned>(self) -> Result<T, TemplateError> {
        T::deserialize(ValueDeserializer::new(self))
    }
}

/// Generates the fixed-width integer methods, which differ only in target type and the
/// visitor call.
macro_rules! deserialize_int {
    ($method:ident, $ty:ty, $visit:ident) => {
        fn $method<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Self::Error> {
            let n: $ty = self.reader.int_as(stringify!($ty))?;

            visitor.$visit(n)
        }
    };
}

impl<'de, 'cfg, 'ctx, R: Resolve> de::Deserializer<'de> for ValueDeserializer<'cfg, 'ctx, R> {
    type Error = TemplateError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.reader.node {
            ConfigValue::Null => visitor.visit_unit(),
            ConfigValue::Bool(b) => visitor.visit_bool(*b),

            ConfigValue::Int(n) => match i64::try_from(*n) {
                Ok(small) => visitor.visit_i64(small),
                Err(_) => visitor.visit_i128(*n),
            },

            ConfigValue::Float(f) => visitor.visit_f64(*f),

            ConfigValue::Str(s) => {
                let rendered = render_str(s, self.reader.ctx)?;

                visitor.visit_string(rendered)
            }

            ConfigValue::Array(_) => self.deserialize_seq(visitor),
            ConfigValue::Table(_) => self.deserialize_map(visitor),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_bool(self.reader.bool_value()?)
    }

    deserialize_int!(deserialize_i8, i8, visit_i8);
    deserialize_int!(deserialize_i16, i16, visit_i16);
    deserialize_int!(deserialize_i32, i32, visit_i32);
    deserialize_int!(deserialize_i64, i64, visit_i64);
    deserialize_int!(deserialize_i128, i128, visit_i128);
    deserialize_int!(deserialize_u8, u8, visit_u8);
    deserialize_int!(deserialize_u16, u16, visit_u16);
    deserialize_int!(deserialize_u32, u32, visit_u32);
    deserialize_int!(deserialize_u64, u64, visit_u64);
    deserialize_int!(deserialize_u128, u128, visit_u128);

    fn deserialize_f32<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Self::Error> {
        let f = self.reader.float_value("f32")?;

        visitor.visit_f32(f as f32)
    }

    fn deserialize_f64<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_f64(self.reader.float_value("f64")?)
    }

    fn deserialize_char<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_char(self.reader.char_value()?)
    }

    fn deserialize_str<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_string(self.reader.string_value()?)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.deserialize_str(visitor)
    }

    serde::forward_to_deserialize_any! { bytes byte_buf }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        if self.reader.is_null() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        if self.reader.is_null() {
            visitor.visit_unit()
        } else {
            Err(self.reader.mismatch("null"))
        }
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_seq(SeqWalk(self.reader.seq()?))
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_map(MapWalk(self.reader.map()?))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_map(visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        let ConfigReader { node, ctx, path } = self.reader;

        match node {
            ConfigValue::Str(s) => {
                let variant = render_str(s, ctx)?;

                visitor.visit_enum(EnumWalk {
                    variant,
                    value: None,
                    ctx,
                    path,
                })
            }

            ConfigValue::Table(entries) if entries.len() == 1 => {
                let (key, value) = &entries[0];
                let reader = ConfigReader::at(node, ctx, path);
                let child_path = reader.child_key(key);

                visitor.visit_enum(EnumWalk {
                    variant: key.clone(),
                    value: Some(value),
                    ctx: reader.ctx,
                    path: child_path,
                })
            }

            _ => Err(ConfigReader::at(node, ctx, path).mismatch("enum")),
        }
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        self.deserialize_str(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }
}
