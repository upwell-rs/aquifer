//! The base defaults: one config tree the application owns, merged under every plan and source
//! and over the field defaults of the bound types.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

mod check;

pub(crate) use check::check_base;

use super::{ConfigError, ConfigErrorKind};
use crate::format::{ConfigFormats, Format, parse};
use crate::sources::Origin;
use crate::{ConfigValue, StaticValue, TemplateError, TemplateErrorKind};

/// The base config of an application: one tree, set with
/// [`ConfigManagerBuilder::defaults`](crate::ConfigManagerBuilder::defaults), that every load and
/// reload starts from.
///
/// Every plan and source merges over it, and the field defaults of the bound types fill only what
/// it leaves out. It is listed first in [`sources`](crate::ConfigManager::sources), as
/// [`Origin::Memory`] with its label, and is never written back.
///
/// With the `embed` feature, `aquifer::defaults!("config/defaults.toml")` builds one at compile
/// time: it reads the file relative to the crate's `Cargo.toml`, picks a built-in format by its
/// extension (or `format = Name`), and makes a syntax error or a malformed `${…}` placeholder a
/// compile error. Its value is usable in a `static`, passed as `.defaults(&DEFAULTS)`. For any
/// other [`Format`], such as one of your own, [`parse`](Self::parse) reads the text once at
/// runtime.
///
/// Either way the text is compiled into the binary in plain text (`defaults!` embeds it, and
/// [`parse`](Self::parse) is usually given an `include_str!`), so it must not hold secrets: use
/// `${…}` placeholders for them instead.
#[derive(Clone)]
pub struct Defaults {
    label: Cow<'static, str>,
    tree: Tree,
}

/// Where a [`Defaults`] tree lives.
#[derive(Clone)]
enum Tree {
    /// Compiled in, converted each time a manager is built.
    Static(&'static StaticValue),
    /// Parsed at runtime, once.
    Parsed(Arc<ConfigValue>),
}

impl Defaults {
    /// Defaults over a tree compiled into the binary, labelled `label`. `tree` must be a table;
    /// `aquifer::defaults!` emits this call.
    #[doc(hidden)]
    pub const fn from_static(label: &'static str, tree: &'static StaticValue) -> Self {
        Self {
            label: Cow::Borrowed(label),
            tree: Tree::Static(tree),
        }
    }

    /// Parses `text` with the format `F`, once, as defaults labelled `label`.
    ///
    /// Text `F` cannot read, or whose top level is not a table, is
    /// [`ConfigErrorKind::Parse`] with the origin [`Origin::Memory`] of `label`. Like every
    /// parse error, it never quotes the text.
    pub fn parse<F: Format + ConfigFormats>(
        label: impl Into<Cow<'static, str>>,
        text: &str,
    ) -> Result<Self, ConfigError> {
        let label = label.into();
        let tree = parse::<F>(text)
            .map_err(TemplateError::from)
            .and_then(table_root)
            .map_err(|source| ConfigErrorKind::Parse {
                origin: Origin::Memory(label.clone()),
                source,
            })?;

        Ok(Self {
            label,
            tree: Tree::Parsed(Arc::new(tree)),
        })
    }

    /// The label the defaults are listed and reported under, such as the file name.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The tree, converted from its static form or shared when parsed.
    pub(crate) fn tree(&self) -> Arc<ConfigValue> {
        match &self.tree {
            Tree::Static(tree) => Arc::new(tree.to_value()),
            Tree::Parsed(tree) => Arc::clone(tree),
        }
    }
}

/// `tree` when its top level is a table; a base under bound paths cannot be anything else.
fn table_root(tree: ConfigValue) -> Result<ConfigValue, TemplateError> {
    match tree {
        ConfigValue::Table(_) => Ok(tree),
        _ => Err(TemplateErrorKind::Message(
            "the top level of the base defaults must be a table".to_string(),
        )
        .into()),
    }
}

/// So a `static` built by `aquifer::defaults!` is passed as `.defaults(&DEFAULTS)`.
impl From<&Defaults> for Defaults {
    fn from(defaults: &Defaults) -> Self {
        defaults.clone()
    }
}

/// Shows the label alone: the tree may hold credentials.
impl fmt::Debug for Defaults {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Defaults")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// The base as the source engine layers it: its origin and its converted tree, shared by the
/// load and every reload of one manager.
#[derive(Clone)]
pub(crate) struct BaseLayer {
    origin: Origin,
    tree: Arc<ConfigValue>,
}

impl BaseLayer {
    /// The layer of `defaults`, converting a static tree once.
    pub(crate) fn new(defaults: &Defaults) -> Self {
        Self {
            origin: Origin::Memory(defaults.label.clone()),
            tree: defaults.tree(),
        }
    }

    /// Where the layer came from, as [`sources`](crate::ConfigManager::sources) lists it.
    pub(crate) fn origin(&self) -> &Origin {
        &self.origin
    }

    /// The base tree, placeholders unresolved.
    pub(crate) fn tree(&self) -> &ConfigValue {
        &self.tree
    }
}

#[cfg(test)]
mod tests;
