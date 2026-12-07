//! The whole-document rewrite: the file's own tree, edited, rendered again.

use std::marker::PhantomData;

use super::{Document, surgery};
use crate::format::Render;
use crate::write::{WriteError, WriteErrorKind};
use crate::{ConfigValue, TemplateError};

/// A document rewritten whole: the file's own tree, with the edits applied, rendered by `F`.
///
/// It keeps every key of the file and adds nothing from other layers, but loses comments and
/// layout, and takes the key order and style `F`'s [`Render`] writes. A rendering format opts
/// in to [`Edit`](super::Edit) with it as its document.
pub struct Rewrite<F> {
    tree: ConfigValue,
    format: PhantomData<fn() -> F>,
}

impl<F: Render> Rewrite<F> {
    /// Opens `text` by parsing it with `F`. A text that is empty or only whitespace is a new,
    /// empty document.
    pub fn open(text: &str) -> Result<Self, TemplateError> {
        let tree = if text.trim().is_empty() {
            ConfigValue::Table(Vec::new())
        } else {
            F::parse(text)?
        };

        Ok(Self {
            tree,
            format: PhantomData,
        })
    }
}

impl<F: Render> Document for Rewrite<F> {
    fn set(&mut self, path: &[&str], value: &ConfigValue) -> Result<(), WriteError> {
        surgery::set(&mut self.tree, path, value.clone()).map_err(|depth| {
            WriteError::from(WriteErrorKind::NotATable {
                path: path.join("."),
                at: path[..depth].join("."),
            })
        })
    }

    fn remove(&mut self, path: &[&str]) -> Result<bool, WriteError> {
        Ok(surgery::remove(&mut self.tree, path))
    }

    fn finish(self) -> Result<String, WriteError> {
        F::render(&self.tree).map_err(|error| WriteErrorKind::Render(error).into())
    }
}
