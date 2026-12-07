//! The paths a write-back must not write: the fields bound types declare as secrets.

use crate::ConfigValue;
use crate::EnumTag;
use crate::schema::{ConfigSchema, ConfigShape, FieldSchema, ValueSchema, VariantPayload};

/// The secret paths of a configuration, from the declared shapes of the types bound in it.
///
/// Only fields that `#[derive(Config)]` marked [`secret`](FieldSchema::secret) are known: a
/// hand-written `Config` is described by its `undeclared_schema`, and a shape traced through
/// serde reads a `Secret<T>` exactly like `T`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SecretPaths {
    paths: Vec<Vec<Key>>,
}

/// One segment of a secret path.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    /// A table key.
    Name(String),
    /// Any key of a map, or any item of an array.
    Any,
}

impl Key {
    fn matches(&self, segment: &str) -> bool {
        match self {
            Self::Name(name) => name == segment,
            Self::Any => true,
        }
    }
}

impl SecretPaths {
    /// The secret paths of the types bound at each `(path, shape)`, where the path is a
    /// binding's dotted property path, empty for the root.
    ///
    /// - A field marked `secret` adds its path.
    /// - Nested config types, newtypes, options and traced structs are walked below their key.
    /// - A flattened field keeps its parent's path.
    /// - An enum's struct and newtype variants add their fields under the variant's key, its
    ///   `content` key, or the enum's own path, as its tagging places them.
    /// - Map values and array items add a segment matching any key or item.
    ///
    /// A config type already being walked is not walked again inside itself, so a recursive
    /// type ends at its first repetition.
    pub(crate) fn of<'s>(bindings: impl IntoIterator<Item = (&'s str, &'s ValueSchema)>) -> Self {
        let mut walk = Walk::default();

        for (path, schema) in bindings {
            walk.prefix = path
                .split('.')
                .filter(|segment| !segment.is_empty())
                .map(|segment| Key::Name(segment.to_string()))
                .collect();
            walk.value(schema);
        }

        Self { paths: walk.found }
    }

    /// Whether setting `path` to `value` writes a secret: the path is a secret path or lies
    /// below one, or `value` is a table holding a node at a secret path below `path`.
    pub(crate) fn guards(&self, path: &[&str], value: &ConfigValue) -> bool {
        self.paths.iter().any(|secret| {
            let shared = secret.len().min(path.len());
            let on_path = secret[..shared]
                .iter()
                .zip(path)
                .all(|(key, segment)| key.matches(segment));

            on_path && (path.len() >= secret.len() || holds(value, &secret[path.len()..]))
        })
    }
}

/// Whether `value` has a node at `rest`.
fn holds(value: &ConfigValue, rest: &[Key]) -> bool {
    let Some((first, rest)) = rest.split_first() else {
        return true;
    };

    match (value, first) {
        (ConfigValue::Table(entries), _) => entries
            .iter()
            .any(|(key, item)| first.matches(key) && holds(item, rest)),
        (ConfigValue::Array(items), Key::Any) => items.iter().any(|item| holds(item, rest)),
        _ => false,
    }
}

/// The walk through the declared shapes: the current path, the secret paths found, and the
/// config types being walked.
#[derive(Default)]
struct Walk {
    prefix: Vec<Key>,
    found: Vec<Vec<Key>>,
    types: Vec<&'static str>,
}

impl Walk {
    fn value(&mut self, schema: &ValueSchema) {
        match schema {
            ValueSchema::Config { rust_type, schema } => self.config(rust_type, schema),
            ValueSchema::Optional(inner) => self.value(inner),
            ValueSchema::Map(inner) | ValueSchema::Array(inner) => {
                self.below(Key::Any, |walk| walk.value(inner));
            }
            ValueSchema::Tuple(items) => {
                self.below(Key::Any, |walk| {
                    items.iter().for_each(|item| walk.value(item))
                });
            }
            ValueSchema::Struct { fields, .. } => {
                for field in fields {
                    self.below(Key::Name(field.name.to_string()), |walk| {
                        walk.value(&field.value);
                    });
                }
            }
            _ => {}
        }
    }

    fn config(&mut self, rust_type: &'static str, schema: &ConfigSchema) {
        if self.types.contains(&rust_type) {
            return;
        }

        self.types.push(rust_type);

        match schema.shape {
            ConfigShape::Struct(fields) => self.fields(fields),
            ConfigShape::Value(value) => self.value(&value()),
            ConfigShape::Enum { tagging, variants } => {
                for variant in variants {
                    let key = match tagging {
                        EnumTag::External => Some(variant.name),
                        EnumTag::Adjacent { content, .. } => Some(content),
                        EnumTag::Internal { .. } | EnumTag::Untagged => None,
                    };

                    self.maybe_below(key, |walk| walk.payload(variant.payload));
                }
            }
            ConfigShape::Undeclared => {}
        }

        self.types.pop();
    }

    fn payload(&mut self, payload: VariantPayload) {
        match payload {
            VariantPayload::Struct(fields) => self.fields(fields),
            VariantPayload::Tuple([value]) => self.value(&value()),
            VariantPayload::Tuple(_) | VariantPayload::Unit => {}
        }
    }

    fn fields(&mut self, fields: &[FieldSchema]) {
        for field in fields {
            let key = Key::Name(field.name.to_string());

            if field.flatten {
                self.value(&(field.value)());
            } else if field.secret {
                self.below(key, |walk| walk.found.push(walk.prefix.clone()));
            } else {
                self.below(key, |walk| walk.value(&(field.value)()));
            }
        }
    }

    fn maybe_below(&mut self, key: Option<&str>, walk: impl FnOnce(&mut Self)) {
        match key {
            Some(key) => self.below(Key::Name(key.to_string()), walk),
            None => walk(self),
        }
    }

    fn below(&mut self, key: Key, walk: impl FnOnce(&mut Self)) {
        self.prefix.push(key);
        walk(self);
        self.prefix.pop();
    }
}

// The fixtures derive `Config`, whose `Codec` and serde attributes need `serde`.
#[cfg(all(test, feature = "serde"))]
mod tests;
