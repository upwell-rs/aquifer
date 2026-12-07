//! The check of the base defaults against a bound type: every key the base sets under the
//! binding's path must be a key the type reads. Keys only; a value's type is the typed read's to
//! report.

use std::any::type_name;

use crate::ConfigValue;
use crate::managed::{Config, ConfigError, ConfigErrorKind};
use crate::schema::{ConfigSchema, ConfigShape, FieldSchema, ValueSchema};

/// Checks the table `base` holds at `path` against `T`'s declared shape: each key must be a
/// field's name or one of its aliases, a field of a flattened struct, or any key at all where a
/// flattened map could take it. Tables under fields whose type declares a shape are checked too.
///
/// Nothing at `path`, a value that is not a table, and shapes that cannot be judged (undeclared,
/// enums, values read as another type) pass. A key `T` does not read is
/// [`ConfigErrorKind::UnknownDefault`].
pub(crate) fn check_base<T: Config>(base: &ConfigValue, path: &str) -> Result<(), ConfigError> {
    let Some(ConfigValue::Table(entries)) = base.get_path(path) else {
        return Ok(());
    };

    match unknown_key(entries, T::SCHEMA.shape, type_name::<T>()) {
        None => Ok(()),
        Some(Unknown { key, type_name }) => Err(ConfigErrorKind::UnknownDefault {
            path: path.to_string(),
            key,
            type_name,
        }
        .into()),
    }
}

/// A key a type does not read: dotted from the checked table, and the type it is missing from.
struct Unknown {
    key: String,
    type_name: &'static str,
}

/// What a key names among a struct's fields.
enum Lookup {
    /// A field, by its name or an alias, directly or through a flattened struct.
    Field(&'static FieldSchema),
    /// No field, but a flattened value that takes any key.
    Open,
    /// Nothing the struct reads.
    Unknown,
}

/// The first key of `entries` that a type of `shape`, named `type_name`, does not read.
fn unknown_key(
    entries: &[(String, ConfigValue)],
    shape: ConfigShape,
    type_name: &'static str,
) -> Option<Unknown> {
    let ConfigShape::Struct(fields) = shape else {
        return None;
    };

    entries
        .iter()
        .find_map(|(key, value)| match lookup(fields, key) {
            Lookup::Field(field) => nested_unknown(key, value, field),
            Lookup::Open => None,
            Lookup::Unknown => Some(Unknown {
                key: key.clone(),
                type_name,
            }),
        })
}

/// The unknown key inside `value`, the table `key` sets for `field`, when the field's type
/// declares a shape; the key comes back prefixed with `key`.
fn nested_unknown(key: &str, value: &ConfigValue, field: &FieldSchema) -> Option<Unknown> {
    let ConfigValue::Table(entries) = value else {
        return None;
    };
    let (rust_type, schema) = declared((field.value)())?;
    let unknown = unknown_key(entries, schema.shape, rust_type)?;

    Some(Unknown {
        key: format!("{key}.{}", unknown.key),
        type_name: unknown.type_name,
    })
}

/// What `key` names among `fields`. A named field wins over a flattened value that would take
/// any key, as serde fills the named field first.
fn lookup(fields: &'static [FieldSchema], key: &str) -> Lookup {
    let mut open = false;

    for field in fields {
        if !field.flatten {
            if field.name == key || field.aliases.contains(&key) {
                return Lookup::Field(field);
            }

            continue;
        }

        match declared((field.value)()) {
            Some((
                _,
                ConfigSchema {
                    shape: ConfigShape::Struct(inner),
                    ..
                },
            )) => match lookup(inner, key) {
                Lookup::Unknown => {}
                Lookup::Open => open = true,
                found @ Lookup::Field(_) => return found,
            },

            _ => open = true,
        }
    }

    if open { Lookup::Open } else { Lookup::Unknown }
}

/// The type name and declared schema of a `#[derive(Config)]` value, seen through `Option`.
fn declared(value: ValueSchema) -> Option<(&'static str, ConfigSchema)> {
    match value {
        ValueSchema::Config { rust_type, schema } => Some((rust_type, schema)),
        ValueSchema::Optional(inner) => declared(*inner),
        _ => None,
    }
}

#[cfg(all(test, feature = "serde"))]
mod tests;
