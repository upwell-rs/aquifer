//! The JSON family's editor: a `jsonc-parser` syntax tree, shared by JSON, sonic-rs JSON and
//! JSON5, so an edit keeps the file's comments, key order and layout.

mod names;

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstObjectProp, CstRootNode};

use self::names::NameStyle;
use super::{Document, surgery};
use crate::ConfigValue;
use crate::error::{TemplateError, TemplateErrorKind};
use crate::format::render::limits::Limits;
use crate::format::{FormatError, FormatId, Location};
use crate::write::{WriteError, WriteErrorKind};

/// The syntax of one format of the JSON family: what its editor reads and how it writes.
pub(in crate::format) struct Dialect {
    /// The format, for errors.
    pub(in crate::format) format: FormatId,
    /// What the format writes, as its `Render` impl checks it.
    pub(in crate::format) limits: &'static Limits,
    /// Whether the text is JSON5 rather than strict JSON.
    pub(in crate::format) json5: bool,
}

/// A JSON, sonic-rs JSON or JSON5 document open for editing, as each of those formats'
/// [`Edit`](crate::format::Edit) opens it.
///
/// Everything an edit does not touch is written back as it was read: comments, whitespace and
/// key order. A set of an existing key replaces only its value. A new key goes at the end of its
/// object, indented like its siblings; an object written on one line is spread over several
/// first. A removed key takes its comma and the comments on its own line with it. JSON is
/// written as strict JSON; JSON5 writes a new key without quotes, or in single quotes, when the
/// object's first key is written that way.
pub struct JsonDocument {
    root: CstRootNode,
    dialect: &'static Dialect,
    /// The added properties whose keys are written in another style than the editor's double
    /// quotes. They are restyled when the document is finished, since the syntax tree can only
    /// look a key up while it is quoted.
    restyled: Vec<(NameStyle, CstObjectProp)>,
}

impl JsonDocument {
    /// Parses `text` with the options of `dialect`. An empty text is a new, empty document.
    pub(in crate::format) fn open(
        text: &str,
        dialect: &'static Dialect,
    ) -> Result<Self, TemplateError> {
        let root = CstRootNode::parse(text, &options(dialect.json5)).map_err(|error| {
            let location = Location::of_offset(text.as_bytes(), error.range().start);

            TemplateErrorKind::Syntax(FormatError::syntax(dialect.format).with_location(location))
        })?;

        Ok(Self {
            root,
            dialect,
            restyled: Vec::new(),
        })
    }

    /// The root object, created in an empty document, or `None` when the root is another value.
    fn root_object(&self) -> Option<CstObject> {
        match self.root.value() {
            Some(_) => self.root.object_value(),
            None => Some(self.root.object_value_or_set()),
        }
    }

    /// Adds `key` with `value` as the last property of `object`, its keys to be written in the
    /// style of the object's first key.
    fn append(&mut self, object: &CstObject, key: &str, value: &ConfigValue) {
        let style = NameStyle::of(object, self.dialect.json5);
        let added = object.append(key, self.input(value));

        if style != NameStyle::Double {
            self.restyled.push((style, added));
        }
    }

    /// `value` as a node to insert. A string is written as its source text, as `Render` writes
    /// it.
    fn input(&self, value: &ConfigValue) -> CstInputValue {
        match value {
            ConfigValue::Null => CstInputValue::Null,
            ConfigValue::Bool(boolean) => CstInputValue::Bool(*boolean),
            ConfigValue::Int(int) => CstInputValue::Number(int.to_string()),
            ConfigValue::Float(float) => CstInputValue::Number(number(*float)),
            ConfigValue::Str(text) => CstInputValue::String(text.to_source()),
            ConfigValue::Array(items) => {
                CstInputValue::Array(items.iter().map(|item| self.input(item)).collect())
            }
            ConfigValue::Table(entries) => CstInputValue::Object(
                entries
                    .iter()
                    .map(|(key, item)| (key.clone(), self.input(item)))
                    .collect(),
            ),
        }
    }
}

impl Document for JsonDocument {
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError> {
        self.dialect
            .limits
            .check_at(self.dialect.format, path, value)
            .map_err(WriteErrorKind::Render)?;

        let Some((last, parents)) = path.split_last() else {
            return Err(surgery::root_replaced());
        };
        let mut object = self
            .root_object()
            .ok_or_else(|| surgery::not_a_table(path, 0))?;

        for (depth, segment) in parents.iter().enumerate() {
            let Some(property) = object.get(segment) else {
                self.append(&object, segment, &surgery::nest(&path[depth + 1..], value));

                return Ok(());
            };

            object = property
                .object_value()
                .ok_or_else(|| surgery::not_a_table(path, depth + 1))?;
        }

        match object.get(last) {
            Some(property) => property.set_value(self.input(value)),
            None => self.append(&object, last, value),
        }

        Ok(())
    }

    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError> {
        let Some((last, parents)) = path.split_last() else {
            return Err(surgery::root_replaced());
        };
        let Some(mut object) = self.root.object_value() else {
            return Ok(false);
        };

        for segment in parents {
            let Some(child) = object
                .get(segment)
                .and_then(|property| property.object_value())
            else {
                return Ok(false);
            };

            object = child;
        }

        let Some(property) = object.get(last) else {
            return Ok(false);
        };

        property.remove();

        Ok(true)
    }

    fn finish(self) -> Result<String, WriteError> {
        for (style, property) in &self.restyled {
            style.restyle(property);
        }

        Ok(self.root.to_string())
    }
}

/// The parser options: JSON5's syntax, or strict JSON with every extension off.
fn options(json5: bool) -> ParseOptions {
    ParseOptions {
        allow_comments: json5,
        allow_loose_object_property_names: json5,
        allow_trailing_commas: json5,
        allow_missing_commas: false,
        allow_single_quoted_strings: json5,
        allow_hexadecimal_numbers: json5,
        allow_unary_plus_numbers: json5,
        allow_bare_decimal_point_numbers: json5,
        allow_non_finite_numbers: json5,
        allow_extended_string_escapes: json5,
    }
}

/// `float` as a number that reads back as the same float: with a fraction or an exponent, so
/// it stays a float, and as JSON5's `Infinity` and `NaN` when it is not finite. A format without
/// those refuses them before this, by its limits.
fn number(float: f64) -> String {
    if float.is_nan() {
        return "NaN".to_string();
    }

    if float.is_infinite() {
        let sign = if float < 0.0 { "-" } else { "" };

        return format!("{sign}Infinity");
    }

    format!("{float:?}")
}
