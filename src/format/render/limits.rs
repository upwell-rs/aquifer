//! Checking a tree against what a built-in format can write, its [`Format::LIMITS`], before its
//! serializer runs, so an unrepresentable node is reported with its path instead of being changed
//! (`serde_json` writes NaN as `null`) or rejected without one.
//!
//! [`Format::LIMITS`]: crate::format::Format::LIMITS

use super::{RenderError, RenderErrorKind};
use crate::ConfigValue;
use crate::format::FormatId;

/// The integers a format reads back as integers.
pub(in crate::format) use crate::format::IntRange as Ints;

/// The values a format can write and read back unchanged.
pub(in crate::format) struct Limits {
    /// Whether the format has a null.
    pub(in crate::format) null: bool,
    /// The integers the format reads back as integers.
    pub(in crate::format) ints: Ints,
    /// Whether the format writes infinite and NaN floats.
    pub(in crate::format) non_finite: bool,
    /// Whether the writer keeps a float with no fraction, such as `1.0`, a float. The `json5`
    /// writer prints it as `1`, which reads back as an integer.
    pub(in crate::format) integral_floats: bool,
    /// Whether the document root must be a table.
    pub(in crate::format) root_table: bool,
}

/// The reason for a float with no fraction, under a writer that prints it as an integer.
pub(in crate::format) const INTEGRAL_FLOAT: RenderErrorKind = RenderErrorKind::Unsupported(
    "the format's writer turns a float with no fraction into an integer",
);

/// One step of a path: a table key or an array index.
enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

impl Limits {
    /// The limits a format declares, as the walk reads them.
    pub(in crate::format) const fn of(limits: upwell_format::Limits) -> Self {
        Self {
            null: limits.null,
            ints: limits.ints,
            non_finite: limits.non_finite,
            integral_floats: limits.integral_floats,
            root_table: limits.root_map,
        }
    }

    /// Checks that format `format` can write every node of `value`.
    pub(in crate::format) fn check(
        &self,
        format: FormatId,
        value: &ConfigValue,
    ) -> Result<(), RenderError> {
        let mut path = Vec::new();

        if self.root_table && !matches!(value, ConfigValue::Table(_)) {
            return Err(RenderError::new(format, "", RenderErrorKind::RootNotTable));
        }

        self.check_node(value, &mut path)
            .map_err(|kind| RenderError::new(format, dotted(&path), kind))
    }

    /// Checks that format `format` can write `value` as the node at the key path `at`, naming
    /// an offending node by its path from the document root.
    #[cfg(all(
        feature = "write",
        any(
            feature = "toml",
            feature = "yaml",
            feature = "json",
            feature = "json5",
            feature = "sonic-rs"
        )
    ))]
    pub(in crate::format) fn check_at<'a>(
        &self,
        format: FormatId,
        at: &[&'a str],
        value: &'a ConfigValue,
    ) -> Result<(), RenderError> {
        let mut path: Vec<Step<'a>> = at.iter().map(|segment| Step::Key(segment)).collect();

        self.check_node(value, &mut path)
            .map_err(|kind| RenderError::new(format, dotted(&path), kind))
    }

    /// Checks `value` and its children, leaving `path` at the offending node on an error.
    fn check_node<'a>(
        &self,
        value: &'a ConfigValue,
        path: &mut Vec<Step<'a>>,
    ) -> Result<(), RenderErrorKind> {
        match value {
            ConfigValue::Null if !self.null => Err(RenderErrorKind::Null),
            ConfigValue::Int(int) => check_int(self.ints, *int),
            ConfigValue::Float(float) => self.check_float(*float),
            ConfigValue::Array(items) => self.check_items(items, path),
            ConfigValue::Table(entries) => self.check_entries(entries, path),
            _ => Ok(()),
        }
    }

    fn check_float(&self, float: f64) -> Result<(), RenderErrorKind> {
        if !float.is_finite() && !self.non_finite {
            return Err(RenderErrorKind::NonFiniteFloat);
        }

        if float.is_finite() && !self.integral_floats && float.fract() == 0.0 {
            return Err(INTEGRAL_FLOAT);
        }

        Ok(())
    }

    fn check_items<'a>(
        &self,
        items: &'a [ConfigValue],
        path: &mut Vec<Step<'a>>,
    ) -> Result<(), RenderErrorKind> {
        for (index, item) in items.iter().enumerate() {
            path.push(Step::Index(index));
            self.check_node(item, path)?;
            path.pop();
        }

        Ok(())
    }

    fn check_entries<'a>(
        &self,
        entries: &'a [(String, ConfigValue)],
        path: &mut Vec<Step<'a>>,
    ) -> Result<(), RenderErrorKind> {
        for (index, (key, item)) in entries.iter().enumerate() {
            path.push(Step::Key(key));

            if entries[..index].iter().any(|(earlier, _)| earlier == key) {
                return Err(RenderErrorKind::DuplicateKey);
            }

            self.check_node(item, path)?;
            path.pop();
        }

        Ok(())
    }
}

/// Checks that `int` is within `range`. A range aquifer does not know is taken as the narrowest,
/// so an integer is refused rather than possibly changed.
fn check_int(range: Ints, int: i128) -> Result<(), RenderErrorKind> {
    let fits_i64 = i64::try_from(int).is_ok();
    let (fits, range) = match range {
        Ints::I128 => return Ok(()),
        Ints::I64OrU64 => (fits_i64 || u64::try_from(int).is_ok(), "i64 or u64"),
        _ => (fits_i64, "i64"),
    };

    if fits {
        Ok(())
    } else {
        Err(RenderErrorKind::IntOutOfRange { range })
    }
}

/// `path` as dotted keys with `[index]` for array items, as the deserializer writes paths.
fn dotted(path: &[Step<'_>]) -> String {
    let mut out = String::new();

    for step in path {
        match step {
            Step::Key(key) if out.is_empty() => out.push_str(key),
            Step::Key(key) => {
                out.push('.');
                out.push_str(key);
            }
            Step::Index(index) => {
                out.push('[');
                out.push_str(&index.to_string());
                out.push(']');
            }
        }
    }

    out
}
