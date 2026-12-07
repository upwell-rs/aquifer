//! Macro-supplied field defaults, applied by filling missing leaves before
//! deserialization.
//!
//! A config type declares per-field default *template strings* (via `#[default = ".."]`).
//! Those defaults are not evaluated in Rust — that would lose templating. Instead they are
//! parsed into config-string leaves and merged *under* the file values, so a missing field
//! falls back to its default and resolves through the normal `${...}` pipeline, producing
//! the real typed value. A `#[config(nested)]` field carries its section's own spec, filled
//! recursively into the section's table.
//!
//! Every default is a string literal known at compile time, so a [`DefaultSpec`] is built
//! entirely from `&'static` data and can live in a `const` — the `#[config]` macro emits one
//! as an associated const, with no runtime allocation.

use crate::error::TemplateError;
use crate::value::{ConfigStr, ConfigValue};

mod nested;
mod variants;

pub use nested::{Direct, NestedDefaults, Optional, Pointer};

/// One field's default: a template, or a nested config section filled from its own spec.
///
/// `key` is the name serde deserializes the field from. A spec written by hand reaches a
/// nested section's defaults through its [`DEFAULTS`](crate::ConfigProperties::DEFAULTS):
///
/// ```
/// use aquifer::{ConfigValue, DefaultSpec, FieldDefault};
///
/// const DATABASE: DefaultSpec = DefaultSpec::Fields(&[FieldDefault::Template {
///     key: "pool",
///     template: "4",
/// }]);
/// const APP: DefaultSpec = DefaultSpec::Fields(&[FieldDefault::Nested {
///     key: "database",
///     spec: &DATABASE,
///     optional: false,
/// }]);
///
/// let mut tree = ConfigValue::Table(Vec::new());
///
/// APP.fill_missing(&mut tree)?;
///
/// assert!(tree.get_path("database.pool").is_some());
/// # Ok::<(), aquifer::TemplateError>(())
/// ```
#[derive(Debug, Clone, Copy)]
pub enum FieldDefault {
    /// `#[config(default = "..")]`: a raw template, used when the field is absent.
    Template {
        /// The field's serde name.
        key: &'static str,

        /// The raw default template, resolved like a file value.
        template: &'static str,
    },

    /// `#[config(nested)]`: a config section whose own defaults fill its table.
    ///
    /// A present table is filled from `spec`. An absent one is created and filled, unless
    /// `optional` is set, in which case it stays absent so an `Option` field stays `None`.
    Nested {
        /// The field's serde name.
        key: &'static str,

        /// The section's defaults.
        spec: &'static DefaultSpec,

        /// Whether an absent section stays absent rather than being created.
        optional: bool,
    },
}

impl FieldDefault {
    /// The serde name of the field this default fills.
    pub const fn key(&self) -> &'static str {
        match self {
            FieldDefault::Template { key, .. } | FieldDefault::Nested { key, .. } => key,
        }
    }
}

/// A `(serde variant tag, that variant's field defaults)` pair.
pub type VariantDefault = (&'static str, &'static [FieldDefault]);

/// How an enum is tagged, so the merge can synthesize the same shape serde deserializes.
///
/// Mirrors serde's representations: externally tagged (`{ Variant: {..} }`), internally
/// tagged (`{ tag: "variant", ..fields }`), adjacently tagged (`{ tag: "variant", content:
/// {..} }`), and untagged (no tag — defaults cannot pick a variant).
#[derive(Debug, Clone, Copy, Default)]
pub enum EnumTag {
    /// `#[serde]` default: `{ Variant: {..} }` or a bare `"Variant"` unit string.
    #[default]
    External,

    /// `#[serde(tag = "..")]`: the tag field lives inline beside the variant's fields.
    Internal { tag: &'static str },

    /// `#[serde(tag = "..", content = "..")]`: the variant's fields live under `content`.
    Adjacent {
        tag: &'static str,
        content: &'static str,
    },

    /// `#[serde(untagged)]`: no tag, so a default variant cannot be synthesized.
    Untagged,
}

/// The shape of a config type's field defaults, emitted by the `#[config]` macro and
/// consumed by the merge step.
///
/// Built from `&'static` data so it is `Copy` and `const`-constructible: the macro emits it as
/// an associated const ([`ConfigProperties::DEFAULTS`](crate::ConfigProperties::DEFAULTS)).
/// Struct defaults fill every missing field; enum defaults fill only the fields of the variant
/// actually present in the config, since variants are mutually exclusive and a phantom variant
/// branch would confuse the deserializer. An enum may also name a **default variant**
/// (`#[default]` on a variant), used when the config selects none.
#[derive(Debug, Clone, Copy, Default)]
pub enum DefaultSpec {
    /// No field carries a default.
    #[default]
    None,

    /// Field defaults for a struct.
    Fields(&'static [FieldDefault]),

    /// Enum defaults.
    Variants {
        /// How the enum is tagged, which decides the synthesized shape.
        tagging: EnumTag,

        /// The `#[default]` variant's `(serde tag, is_unit)`, selected when the config
        /// names no variant. `is_unit` chooses the synthesized shape: no field payload for
        /// a unit variant, the variant's defaults otherwise.
        default: Option<(&'static str, bool)>,

        /// Per-variant field defaults, keyed by serde tag.
        fields: &'static [VariantDefault],
    },
}

impl DefaultSpec {
    /// The empty default — the value a type with no field defaults carries.
    pub const fn none() -> Self {
        DefaultSpec::None
    }

    /// Whether this spec carries no defaults at all.
    pub const fn is_none(&self) -> bool {
        matches!(self, DefaultSpec::None)
    }

    /// Fills missing leaves of `subtree` in place from these defaults. Existing values are
    /// never overwritten; only absent fields are added.
    ///
    /// For [`Fields`](DefaultSpec::Fields) the subtree is treated as a table and every
    /// missing field is filled. For [`Variants`](DefaultSpec::Variants) only the fields of
    /// the variant present in the config are filled; when no variant is present the
    /// `#[default]` variant (if any) is synthesized in the enum's tagged shape.
    ///
    /// A [`Nested`](FieldDefault::Nested) field is filled recursively from its section's spec.
    pub fn fill_missing(&self, subtree: &mut ConfigValue) -> Result<(), TemplateError> {
        self.fill(subtree, false)
    }

    /// [`fill_missing`](Self::fill_missing), typing scalar defaults when `coerce` is set
    /// (see [`fill_fields`]).
    fn fill(&self, subtree: &mut ConfigValue, coerce: bool) -> Result<(), TemplateError> {
        match self {
            DefaultSpec::None => Ok(()),
            DefaultSpec::Fields(fields) => fill_fields(subtree, fields, coerce),

            DefaultSpec::Variants {
                tagging,
                default,
                fields,
            } => variants::fill_variants(subtree, tagging, default, fields, coerce),
        }
    }
}

/// Ensures `subtree` is a table and adds any field absent from it, parsed from its default
/// template. A non-table subtree is left as-is (the deserializer reports the type mismatch).
///
/// `coerce` types literal scalar defaults (numbers/bools) as `Int`/`Bool`/`Float` rather than
/// strings — required where serde buffers content (internally/adjacently-tagged enums) and so
/// would not coerce a string default to a numeric field. See [`default_value`].
fn fill_fields(
    subtree: &mut ConfigValue,
    fields: &[FieldDefault],
    coerce: bool,
) -> Result<(), TemplateError> {
    let ConfigValue::Table(entries) = subtree else {
        return Ok(());
    };

    fill_entries(entries, fields, coerce)
}

/// Adds any field absent from `entries`, parsed from its default template, and fills every
/// nested section.
fn fill_entries(
    entries: &mut Vec<(String, ConfigValue)>,
    fields: &[FieldDefault],
    coerce: bool,
) -> Result<(), TemplateError> {
    for field in fields {
        let position = entries.iter().position(|(key, _)| key == field.key());

        match (field, position) {
            (FieldDefault::Template { .. }, Some(_)) => {}

            (FieldDefault::Template { key, template }, None) => {
                entries.push(((*key).to_string(), default_value(template, coerce)?));
            }

            (FieldDefault::Nested { spec, .. }, Some(index)) => {
                spec.fill(&mut entries[index].1, coerce)?;
            }

            (FieldDefault::Nested { optional: true, .. }, None) => {}

            (FieldDefault::Nested { key, spec, .. }, None) => {
                let mut section = ConfigValue::Table(Vec::new());

                spec.fill(&mut section, coerce)?;
                entries.push(((*key).to_string(), section));
            }
        }
    }

    Ok(())
}

/// Parses a default template into a config value.
///
/// A template (anything with a `${..}` placeholder) is always a string leaf, since it resolves
/// through the pipeline. When `coerce` is set, a placeholder-free literal that reads as an
/// integer, bool, or float is stored as that scalar — matching how a config file would carry
/// it, so serde's content-buffered deserialization (internally/adjacently-tagged enums) sees a
/// numeric field as a number rather than a string it refuses to coerce.
fn default_value(raw: &str, coerce: bool) -> Result<ConfigValue, TemplateError> {
    let parsed = ConfigStr::parse(raw)?;

    if coerce && let Some(literal) = parsed.as_literal() {
        if let Ok(int) = literal.parse::<i128>() {
            return Ok(ConfigValue::Int(int));
        }

        if let Ok(boolean) = literal.parse::<bool>() {
            return Ok(ConfigValue::Bool(boolean));
        }

        if let Ok(float) = literal.parse::<f64>() {
            return Ok(ConfigValue::Float(float));
        }
    }

    Ok(ConfigValue::Str(parsed))
}

#[cfg(test)]
mod tests;
