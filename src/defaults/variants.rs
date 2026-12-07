//! Enum defaults: the present variant's fields, or the `#[default]` variant synthesized in the
//! enum's tagged shape.

use super::{EnumTag, FieldDefault, VariantDefault, fill_entries, fill_fields};
use crate::error::TemplateError;
use crate::value::ConfigValue;

/// Applies enum defaults in the enum's tagged shape.
///
/// `coerce` is inherited from the enclosing value: an externally tagged enum inside
/// serde-buffered content (a nested section in an internally tagged variant) still needs its
/// scalar defaults typed. See [`fill_fields`].
pub(super) fn fill_variants(
    subtree: &mut ConfigValue,
    tagging: &EnumTag,
    default: &Option<(&'static str, bool)>,
    fields: &[VariantDefault],
    coerce: bool,
) -> Result<(), TemplateError> {
    match tagging {
        EnumTag::External => fill_external(subtree, default, fields, coerce),
        EnumTag::Internal { tag } => fill_internal(subtree, tag, default, fields),
        EnumTag::Adjacent { tag, content } => fill_adjacent(subtree, tag, content, default, fields),
        // Untagged enums carry no discriminant, so a default variant cannot be chosen.
        EnumTag::Untagged => Ok(()),
    }
}

/// The variant's field defaults, by serde tag.
fn variant_fields<'a>(fields: &'a [VariantDefault], tag: &str) -> Option<&'a [FieldDefault]> {
    fields
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, defaults)| *defaults)
}

/// Externally tagged (`{ Variant: {..} }` / `"Variant"`): a selected variant is a
/// single-entry tag table whose inner fields are filled; when none is selected (an empty
/// table) the default variant is synthesized as a bare tag string (unit) or a
/// `{ tag: { ..defaults } }` table.
///
/// The variant payload deserializes directly with its known field types, so string defaults
/// coerce on their own unless the whole enum sits in buffered content (`coerce`).
fn fill_external(
    subtree: &mut ConfigValue,
    default: &Option<(&'static str, bool)>,
    fields: &[VariantDefault],
    coerce: bool,
) -> Result<(), TemplateError> {
    let no_variant_selected = matches!(subtree, ConfigValue::Table(entries) if entries.is_empty());

    if !no_variant_selected {
        if let ConfigValue::Table(entries) = subtree {
            for (tag, inner) in entries.iter_mut() {
                if let Some(variant_fields) = variant_fields(fields, tag) {
                    fill_fields(inner, variant_fields, coerce)?;
                }
            }
        }

        return Ok(());
    }

    let (tag, is_unit) = match default {
        Some(default) => default,
        None => return Ok(()),
    };

    if *is_unit {
        *subtree = ConfigValue::parsed_str(tag)?;

        return Ok(());
    }

    let mut inner = ConfigValue::Table(Vec::new());

    if let Some(variant_fields) = variant_fields(fields, tag) {
        fill_fields(&mut inner, variant_fields, coerce)?;
    }

    *subtree = ConfigValue::Table(vec![((*tag).to_string(), inner)]);

    Ok(())
}

/// Internally tagged (`{ tag: "variant", ..fields }`): the variant is read from the inline
/// `tag` field and its fields are filled at the same level; when the tag field is absent the
/// default variant is synthesized by inserting the tag field (plus its field defaults).
fn fill_internal(
    subtree: &mut ConfigValue,
    tag_key: &str,
    default: &Option<(&'static str, bool)>,
    fields: &[VariantDefault],
) -> Result<(), TemplateError> {
    let ConfigValue::Table(entries) = subtree else {
        return Ok(());
    };

    if let Some(variant) = tag_value(entries, tag_key) {
        if let Some(variant_fields) = variant_fields(fields, &variant) {
            fill_entries(entries, variant_fields, true)?;
        }

        return Ok(());
    }

    let (tag, is_unit) = match default {
        Some(default) => default,
        None => return Ok(()),
    };

    entries.push((tag_key.to_string(), ConfigValue::parsed_str(tag)?));

    if !*is_unit && let Some(variant_fields) = variant_fields(fields, tag) {
        fill_entries(entries, variant_fields, true)?;
    }

    Ok(())
}

/// Adjacently tagged (`{ tag: "variant", content: {..} }`): the variant is read from the
/// `tag` field and its fields filled under `content`; when the tag field is absent the
/// default variant is synthesized as `{ tag: "variant" }` (unit) or with a filled `content`.
fn fill_adjacent(
    subtree: &mut ConfigValue,
    tag_key: &str,
    content_key: &str,
    default: &Option<(&'static str, bool)>,
    fields: &[VariantDefault],
) -> Result<(), TemplateError> {
    let ConfigValue::Table(entries) = subtree else {
        return Ok(());
    };

    if let Some(variant) = tag_value(entries, tag_key) {
        if let Some(variant_fields) = variant_fields(fields, &variant) {
            fill_content(entries, content_key, variant_fields)?;
        }

        return Ok(());
    }

    let (tag, is_unit) = match default {
        Some(default) => default,
        None => return Ok(()),
    };

    entries.push((tag_key.to_string(), ConfigValue::parsed_str(tag)?));

    if !*is_unit {
        let variant_fields = variant_fields(fields, tag).unwrap_or(&[]);

        fill_content(entries, content_key, variant_fields)?;
    }

    Ok(())
}

/// Fills `fields` into the `content` sub-table of `entries`, creating it if absent. Coerces
/// scalar defaults, since adjacently-tagged content is also buffered by serde.
fn fill_content(
    entries: &mut Vec<(String, ConfigValue)>,
    content_key: &str,
    fields: &[FieldDefault],
) -> Result<(), TemplateError> {
    let content = match entries.iter_mut().find(|(key, _)| key == content_key) {
        Some((_, value)) => value,

        None => {
            entries.push((content_key.to_string(), ConfigValue::Table(Vec::new())));

            &mut entries.last_mut().expect("just pushed").1
        }
    };

    fill_fields(content, fields, true)
}

/// The literal value of the `tag_key` field in `entries`, if it is a plain string — the
/// selected variant's tag. `None` when absent or not a literal string.
fn tag_value(entries: &[(String, ConfigValue)], tag_key: &str) -> Option<String> {
    let value = entries.iter().find(|(key, _)| key == tag_key)?;

    match &value.1 {
        ConfigValue::Str(s) => s.as_literal().map(str::to_string),
        _ => None,
    }
}
