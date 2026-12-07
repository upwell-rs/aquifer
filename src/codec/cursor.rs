//! Lending cursors over the children of an array or table node.
//!
//! Every child reader borrows the one [`ResolveCtx`] of the read mutably, so only one child
//! can be alive at a time. That rules out `Iterator`, whose items may all be held at once;
//! each cursor has an inherent `next` instead, used as `while let Some(child) = seq.next()`.

use super::reader::ConfigReader;
use crate::resolve::{Resolve, ResolveCtx};
use crate::value::ConfigValue;

/// A cursor over the elements of an array node, from [`ConfigReader::seq`].
pub struct SeqReader<'cfg, 'ctx, R> {
    items: &'cfg [ConfigValue],
    index: usize,
    ctx: &'ctx mut ResolveCtx<'cfg, R>,
    path: String,
}

impl<'cfg, 'ctx, R: Resolve> SeqReader<'cfg, 'ctx, R> {
    pub(super) fn new(
        items: &'cfg [ConfigValue],
        ctx: &'ctx mut ResolveCtx<'cfg, R>,
        path: String,
    ) -> Self {
        Self {
            items,
            index: 0,
            ctx,
            path,
        }
    }

    /// A reader over the next element, whose path is this node's path with `[index]`
    /// appended, or `None` after the last one.
    #[expect(
        clippy::should_implement_trait,
        reason = "a lending cursor: each element borrows the shared context, which `Iterator` cannot express"
    )]
    pub fn next(&mut self) -> Option<ConfigReader<'cfg, '_, R>> {
        let node = self.items.get(self.index)?;
        let path = format!("{}[{}]", self.path, self.index);

        self.index += 1;

        Some(ConfigReader::at(node, &mut *self.ctx, path))
    }

    /// How many elements [`next`](Self::next) has yet to return.
    pub fn remaining(&self) -> usize {
        self.items.len() - self.index
    }
}

/// A cursor over the entries of a table node, from [`ConfigReader::map`], in the table's
/// order.
pub struct MapReader<'cfg, 'ctx, R> {
    entries: &'cfg [(String, ConfigValue)],
    index: usize,
    ctx: &'ctx mut ResolveCtx<'cfg, R>,
    path: String,
}

impl<'cfg, 'ctx, R: Resolve> MapReader<'cfg, 'ctx, R> {
    pub(super) fn new(
        entries: &'cfg [(String, ConfigValue)],
        ctx: &'ctx mut ResolveCtx<'cfg, R>,
        path: String,
    ) -> Self {
        Self {
            entries,
            index: 0,
            ctx,
            path,
        }
    }

    /// The next entry's key, borrowed from the tree, and a reader over its value, or `None`
    /// after the last one. Keys are literal: they are never resolved.
    #[expect(
        clippy::should_implement_trait,
        reason = "a lending cursor: each value borrows the shared context, which `Iterator` cannot express"
    )]
    pub fn next(&mut self) -> Option<(&'cfg str, ConfigReader<'cfg, '_, R>)> {
        let (key, node) = self.entries.get(self.index)?;
        let path = if self.path.is_empty() {
            key.clone()
        } else {
            format!("{}.{}", self.path, key)
        };

        self.index += 1;

        Some((key, ConfigReader::at(node, &mut *self.ctx, path)))
    }

    /// The key [`next`](Self::next) returns next, without moving the cursor. Only the serde
    /// bridge needs it, to hand serde a key before its value.
    #[cfg(feature = "serde")]
    pub(crate) fn peek_key(&self) -> Option<&'cfg str> {
        self.entries.get(self.index).map(|(key, _)| key.as_str())
    }

    /// How many entries [`next`](Self::next) has yet to return.
    pub fn remaining(&self) -> usize {
        self.entries.len() - self.index
    }
}
