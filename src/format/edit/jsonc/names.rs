//! How JSON5 writes an object's keys: in double quotes, in single quotes, or bare.

use jsonc_parser::cst::{CstObject, CstObjectProp, ObjectPropName};

/// How an object writes its keys, taken from its first key. JSON always quotes them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NameStyle {
    /// `"key"`, as the editor writes a key and as JSON requires.
    Double,
    /// `'key'`, in JSON5.
    Single,
    /// `key`, in JSON5, for a key that is an identifier.
    Bare,
}

impl NameStyle {
    /// The style of `object`'s first key, `Double` outside JSON5 or for an empty object.
    pub(super) fn of(object: &CstObject, json5: bool) -> Self {
        let first = object.properties().first().and_then(CstObjectProp::name);

        match first {
            Some(_) if !json5 => Self::Double,
            Some(ObjectPropName::Word(_)) => Self::Bare,
            Some(ObjectPropName::String(name)) if name.raw_value().starts_with('\'') => {
                Self::Single
            }
            _ => Self::Double,
        }
    }

    /// Writes the key of `property`, and the keys of every object in its value, in this style.
    /// A key the style cannot write as it is keeps its double quotes.
    ///
    /// A restyled key no longer decodes as a quoted string, which the syntax tree's lookups
    /// expect, so this runs only once no edit looks a key up any more.
    pub(super) fn restyle(self, property: &CstObjectProp) {
        if self == Self::Double {
            return;
        }

        if let Some(name) = property.name().and_then(|name| name.as_string_lit())
            && let Ok(key) = name.decoded_value()
            && let Some(raw) = self.raw(&key)
        {
            name.set_raw_value(raw);
        }

        if let Some(object) = property.object_value() {
            for child in object.properties() {
                self.restyle(&child);
            }
        }
    }

    /// `key` as this style writes it, or `None` when it cannot without escapes.
    fn raw(self, key: &str) -> Option<String> {
        match self {
            Self::Bare if is_identifier(key) => Some(key.to_string()),
            Self::Single
                if key
                    .chars()
                    .all(|c| !matches!(c, '\'' | '\\') && !c.is_control()) =>
            {
                Some(format!("'{key}'"))
            }
            _ => None,
        }
    }
}

/// Whether `key` is an ASCII identifier, which JSON5 writes without quotes.
fn is_identifier(key: &str) -> bool {
    let mut chars = key.chars();

    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || matches!(first, '_' | '$'))
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$'))
}
