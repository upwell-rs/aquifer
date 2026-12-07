//! [`ConfigReader`]: a cursor over one node, with the scalar coercion rules every read shares.

use aquifer_value::StrKind;

use super::cursor::{MapReader, SeqReader};
use super::{Codec, at_path};
use crate::error::{TemplateError, TemplateErrorKind};
use crate::resolve::{Resolve, ResolveCtx, render_str};
use crate::{ConfigStr, ConfigValue};

/// The shape of a node as it stands in the tree, before anything is resolved: a `${…}`
/// placeholder is a `Str` whatever it resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// `null`, or a value the format has no other kind for.
    Null,
    /// A boolean.
    Bool,
    /// An integer.
    Int,
    /// A floating point number.
    Float,
    /// A string, which may hold placeholders.
    Str,
    /// An array.
    Seq,
    /// A table.
    Map,
}

/// A cursor over one node of the config tree, which a [`Codec`] reads its value from.
///
/// It holds the node, the [`ResolveCtx`] shared by every reader of one read (the budgets, the
/// root that property paths resolve against, the resolvers and the record of resolved
/// placeholders) and the node's path, which every error it reports is stamped with.
///
/// The scalar accessors consume the reader. A full `${…}` placeholder takes the type the
/// accessor asks for, so `"${PORT}"` reads as an integer through [`int`](Self::int), while a
/// templated leaf such as `"${HOST}:${PORT}"` can only be read with [`str`](Self::str).
pub struct ConfigReader<'cfg, 'ctx, R> {
    pub(crate) node: &'cfg ConfigValue,
    pub(crate) ctx: &'ctx mut ResolveCtx<'cfg, R>,
    pub(crate) path: String,
}

impl<'cfg, 'ctx, R: Resolve> ConfigReader<'cfg, 'ctx, R> {
    /// A reader over `node`, at the root path (its errors carry no path).
    ///
    /// Placeholders that name a property path resolve against the root of `ctx`, not
    /// `node`.
    pub fn new(node: &'cfg ConfigValue, ctx: &'ctx mut ResolveCtx<'cfg, R>) -> Self {
        Self::at(node, ctx, String::new())
    }

    pub(crate) fn at(
        node: &'cfg ConfigValue,
        ctx: &'ctx mut ResolveCtx<'cfg, R>,
        path: String,
    ) -> Self {
        Self { node, ctx, path }
    }

    /// The node's kind, without resolving anything.
    pub fn kind(&self) -> NodeKind {
        match self.node {
            ConfigValue::Null => NodeKind::Null,
            ConfigValue::Bool(_) => NodeKind::Bool,
            ConfigValue::Int(_) => NodeKind::Int,
            ConfigValue::Float(_) => NodeKind::Float,
            ConfigValue::Str(_) => NodeKind::Str,
            ConfigValue::Array(_) => NodeKind::Seq,
            ConfigValue::Table(_) => NodeKind::Map,
        }
    }

    /// Whether the node is `null`, without resolving anything.
    pub fn is_null(&self) -> bool {
        matches!(self.node, ConfigValue::Null)
    }

    /// The node's dotted path, such as `server.ports[1]`, relative to where the read started.
    /// Empty at the start.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `kind` stamped with this node's path, for a [`Codec`] to report.
    pub fn error(&self, kind: TemplateErrorKind) -> TemplateError {
        at_path(&self.path, kind)
    }

    /// A [`TypeMismatch`](TemplateErrorKind::TypeMismatch) between `expected` and this node's
    /// kind, stamped with its path.
    pub fn mismatch(&self, expected: &'static str) -> TemplateError {
        self.error(TemplateErrorKind::TypeMismatch {
            expected,
            found: self.node.type_label(),
        })
    }

    /// The string, with every placeholder rendered. Templated text is allowed.
    pub fn str(mut self) -> Result<String, TemplateError> {
        self.string_value()
    }

    /// A boolean, or a string (a full placeholder) that parses as one.
    pub fn bool(mut self) -> Result<bool, TemplateError> {
        self.bool_value()
    }

    /// An integer narrowed to `T`, or a string (a full placeholder) that parses as one. A
    /// value outside `T`'s range is [`OutOfRange`](TemplateErrorKind::OutOfRange). Errors
    /// name `T` by [`type_name`](std::any::type_name).
    pub fn int<T: TryFrom<i128>>(mut self) -> Result<T, TemplateError> {
        self.int_as(std::any::type_name::<T>())
    }

    /// A float, an integer, or a string (a full placeholder) that parses as a float.
    pub fn float(mut self) -> Result<f64, TemplateError> {
        self.float_value("f64")
    }

    /// A cursor over the elements of an array node.
    pub fn seq(self) -> Result<SeqReader<'cfg, 'ctx, R>, TemplateError> {
        match self.node {
            ConfigValue::Array(items) => Ok(SeqReader::new(items, self.ctx, self.path)),
            _ => Err(self.mismatch("array")),
        }
    }

    /// A cursor over the entries of a table node.
    pub fn map(self) -> Result<MapReader<'cfg, 'ctx, R>, TemplateError> {
        match self.node {
            ConfigValue::Table(entries) => Ok(MapReader::new(entries, self.ctx, self.path)),
            _ => Err(self.mismatch("table")),
        }
    }

    /// A reader over the field `name` of a table node, or `None` when the field is absent
    /// or the node is not a table.
    pub fn field(&mut self, name: &str) -> Option<ConfigReader<'cfg, '_, R>> {
        let node = self.entry(name)?;
        let path = self.child_key(name);

        Some(ConfigReader::at(node, &mut *self.ctx, path))
    }

    /// Decodes the field `name` of a table node as `T`. An absent field reads as
    /// [`T::absent`](Codec::absent): `None` for an `Option`, an error for most types. A node
    /// that is not a table is a [`TypeMismatch`](TemplateErrorKind::TypeMismatch).
    pub fn get<T: Codec>(&mut self, name: &str) -> Result<T, TemplateError> {
        if !matches!(self.node, ConfigValue::Table(_)) {
            return Err(self.mismatch("table"));
        }

        let path = self.child_key(name);

        match self.entry(name) {
            Some(node) => T::decode(ConfigReader::at(node, &mut *self.ctx, path)),
            None => T::absent::<R>(&path),
        }
    }

    /// The first entry named `name` when the node is a table.
    fn entry(&self, name: &str) -> Option<&'cfg ConfigValue> {
        let ConfigValue::Table(entries) = self.node else {
            return None;
        };

        entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, node)| node)
    }

    /// The path of the table entry `key` below this node.
    pub(crate) fn child_key(&self, key: &str) -> String {
        if self.path.is_empty() {
            key.to_string()
        } else {
            format!("{}.{}", self.path, key)
        }
    }

    /// A string leaf rendered to one string; any other node is a mismatch.
    pub(crate) fn string_value(&mut self) -> Result<String, TemplateError> {
        match self.node {
            ConfigValue::Str(s) => render_str(s, self.ctx),
            _ => Err(self.mismatch("string")),
        }
    }

    /// A string leaf that renders to exactly one character.
    pub(crate) fn char_value(&mut self) -> Result<char, TemplateError> {
        let rendered = match self.node {
            ConfigValue::Str(s) => render_str(s, self.ctx)?,
            _ => return Err(self.mismatch("char")),
        };
        let mut chars = rendered.chars();

        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(c),
            _ => Err(self.error(TemplateErrorKind::ParseAs { target: "char" })),
        }
    }

    /// A boolean node, or a non-templated string leaf that parses as one.
    pub(crate) fn bool_value(&mut self) -> Result<bool, TemplateError> {
        match self.node {
            ConfigValue::Bool(b) => Ok(*b),

            ConfigValue::Str(s) => self
                .scalar_text(s, "bool")?
                .parse::<bool>()
                .map_err(|_| self.error(TemplateErrorKind::ParseAs { target: "bool" })),

            _ => Err(self.mismatch("bool")),
        }
    }

    /// An integer narrowed to `T`, errors naming `target`.
    pub(crate) fn int_as<T: TryFrom<i128>>(
        &mut self,
        target: &'static str,
    ) -> Result<T, TemplateError> {
        let n = self.int_value(target)?;

        T::try_from(n).map_err(|_| self.error(TemplateErrorKind::OutOfRange { target }))
    }

    /// An integer node, or a non-templated string leaf that parses as one, before narrowing.
    pub(crate) fn int_value(&mut self, target: &'static str) -> Result<i128, TemplateError> {
        match self.node {
            ConfigValue::Int(n) => Ok(*n),

            ConfigValue::Str(s) => self
                .scalar_text(s, target)?
                .parse::<i128>()
                .map_err(|_| self.error(TemplateErrorKind::ParseAs { target })),

            _ => Err(self.mismatch(target)),
        }
    }

    /// A float or integer node, or a non-templated string leaf that parses as a float.
    pub(crate) fn float_value(&mut self, target: &'static str) -> Result<f64, TemplateError> {
        match self.node {
            ConfigValue::Float(f) => Ok(*f),
            ConfigValue::Int(n) => Ok(*n as f64),

            ConfigValue::Str(s) => self
                .scalar_text(s, target)?
                .parse::<f64>()
                .map_err(|_| self.error(TemplateErrorKind::ParseAs { target })),

            _ => Err(self.mismatch(target)),
        }
    }

    /// The text a non-string scalar parses from. A full placeholder resolves to its raw value
    /// and a literal is itself. A templated leaf is rendered (so its failures and resolved
    /// placeholders are those of any other read) and then rejected as
    /// [`PartialInNonString`](TemplateErrorKind::PartialInNonString): it can only be a string.
    fn scalar_text(
        &mut self,
        s: &ConfigStr,
        target: &'static str,
    ) -> Result<String, TemplateError> {
        if let Some(placeholder) = s.as_full() {
            return self.ctx.resolve_placeholder(placeholder);
        }

        let rendered = render_str(s, self.ctx)?;

        if s.kind() == StrKind::Templated {
            return Err(self.error(TemplateErrorKind::PartialInNonString { target }));
        }

        Ok(rendered)
    }
}
