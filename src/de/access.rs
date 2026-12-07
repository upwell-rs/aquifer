//! serde's access traits over the reader's cursors: arrays, tables and enums.

use serde::de::value::StrDeserializer;
use serde::de::{
    DeserializeSeed, Deserializer, EnumAccess, IntoDeserializer, MapAccess, SeqAccess,
    VariantAccess, Visitor,
};

use super::ValueDeserializer;
use crate::codec::{ConfigReader, MapReader, SeqReader};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::resolve::{Resolve, ResolveCtx};
use crate::value::ConfigValue;

/// `SeqAccess` over an array node, handing each element a child deserializer.
pub(super) struct SeqWalk<'cfg, 'ctx, R>(pub(super) SeqReader<'cfg, 'ctx, R>);

impl<'de, 'cfg, 'ctx, R: Resolve> SeqAccess<'de> for SeqWalk<'cfg, 'ctx, R> {
    type Error = TemplateError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Self::Error> {
        match self.0.next() {
            Some(element) => seed.deserialize(ValueDeserializer::new(element)).map(Some),
            None => Ok(None),
        }
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.0.remaining())
    }
}

/// `MapAccess` over a table node. Keys are literal strings; values get child
/// deserializers carrying the extended path.
pub(super) struct MapWalk<'cfg, 'ctx, R>(pub(super) MapReader<'cfg, 'ctx, R>);

impl<'de, 'cfg, 'ctx, R: Resolve> MapAccess<'de> for MapWalk<'cfg, 'ctx, R> {
    type Error = TemplateError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Self::Error> {
        let Some(key) = self.0.peek_key() else {
            return Ok(None);
        };
        let key: StrDeserializer<'_, TemplateError> = key.into_deserializer();

        seed.deserialize(key).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, Self::Error> {
        let (_, value) = self
            .0
            .next()
            .expect("serde asks for a value only after a key was returned");

        seed.deserialize(ValueDeserializer::new(value))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.0.remaining())
    }
}

/// `EnumAccess` for both representations: a bare string (unit variant) and a
/// single-entry table (tagged variant whose value drives the variant data).
pub(super) struct EnumWalk<'cfg, 'ctx, R> {
    pub(super) variant: String,
    pub(super) value: Option<&'cfg ConfigValue>,
    pub(super) ctx: &'ctx mut ResolveCtx<'cfg, R>,
    pub(super) path: String,
}

impl<'de, 'cfg, 'ctx, R: Resolve> EnumAccess<'de> for EnumWalk<'cfg, 'ctx, R> {
    type Error = TemplateError;
    type Variant = VariantWalk<'cfg, 'ctx, R>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Self::Variant), Self::Error> {
        let variant_de: StrDeserializer<'_, TemplateError> =
            self.variant.as_str().into_deserializer();
        let variant = seed.deserialize(variant_de)?;
        let access = VariantWalk {
            value: self.value,
            ctx: self.ctx,
            path: self.path,
        };

        Ok((variant, access))
    }
}

/// The variant-data side of an enum: a unit variant carries no value, while
/// newtype/tuple/struct variants deserialize the table entry's value.
pub(super) struct VariantWalk<'cfg, 'ctx, R> {
    value: Option<&'cfg ConfigValue>,
    ctx: &'ctx mut ResolveCtx<'cfg, R>,
    path: String,
}

impl<'cfg, 'ctx, R: Resolve> VariantWalk<'cfg, 'ctx, R> {
    /// A deserializer over the variant's value, or a mismatch naming the `expected` variant
    /// shape when the variant was a bare string.
    fn data(
        self,
        expected: &'static str,
    ) -> Result<ValueDeserializer<'cfg, 'ctx, R>, TemplateError> {
        let Some(value) = self.value else {
            return Err(TemplateError::at(
                self.path,
                TemplateErrorKind::TypeMismatch {
                    expected,
                    found: "unit",
                },
            ));
        };

        Ok(ValueDeserializer::new(ConfigReader::at(
            value, self.ctx, self.path,
        )))
    }
}

impl<'de, 'cfg, 'ctx, R: Resolve> VariantAccess<'de> for VariantWalk<'cfg, 'ctx, R> {
    type Error = TemplateError;

    fn unit_variant(self) -> Result<(), Self::Error> {
        match self.value {
            None | Some(ConfigValue::Null) => Ok(()),
            Some(other) => Err(TemplateError::at(
                self.path,
                TemplateErrorKind::TypeMismatch {
                    expected: "unit variant",
                    found: other.type_label(),
                },
            )),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<T::Value, Self::Error> {
        seed.deserialize(self.data("newtype variant")?)
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.data("tuple variant")?.deserialize_seq(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.data("struct variant")?.deserialize_map(visitor)
    }
}
