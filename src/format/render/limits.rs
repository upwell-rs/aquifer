//! Checking a tree against what a built-in format can write, its [`Format::LIMITS`], before its
//! serializer runs, so an unrepresentable node is reported with its path instead of being changed
//! (`serde_json` writes NaN as `null`) or rejected without one. A file edit runs the same walk
//! for the keys a table repeats, which no document holds.
//!
//! [`Format::LIMITS`]: crate::format::Format::LIMITS

use upwell_format::Limits;

use super::{RenderError, RenderErrorKind};
use crate::ConfigValue;
use crate::format::{FormatId, IntRange};

/// The reason for a float with no fraction, under a writer that prints it as an integer.
pub(in crate::format) const INTEGRAL_FLOAT: RenderErrorKind = RenderErrorKind::Unsupported(
    "the format's writer turns a float with no fraction into an integer",
);

/// One step of a path: a table key or an array index.
enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

/// Checks that format `format` can write every node of `value`, a document's root, within
/// `limits`.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
pub(in crate::format) fn check(
    limits: Limits,
    format: FormatId,
    value: &ConfigValue,
) -> Result<(), RenderError> {
    if limits.root_map && !matches!(value, ConfigValue::Table(_)) {
        return Err(RenderError::new(format, "", RenderErrorKind::RootNotTable));
    }

    walk(limits, format, Vec::new(), value)
}

/// [`check`] for `value`, the node at the dotted path `at` of a document, which the path of an
/// error starts with.
#[cfg(feature = "write")]
pub(crate) fn check_at(
    limits: Limits,
    format: FormatId,
    at: &str,
    value: &ConfigValue,
) -> Result<(), RenderError> {
    walk(limits, format, vec![Step::Key(at)], value)
}

/// Checks `value`, the node at `path`.
fn walk<'a>(
    limits: Limits,
    format: FormatId,
    mut path: Vec<Step<'a>>,
    value: &'a ConfigValue,
) -> Result<(), RenderError> {
    check_node(limits, value, &mut path)
        .map_err(|kind| RenderError::new(format, dotted(&path), kind))
}

/// Checks `value` and its children, leaving `path` at the offending node on an error.
fn check_node<'a>(
    limits: Limits,
    value: &'a ConfigValue,
    path: &mut Vec<Step<'a>>,
) -> Result<(), RenderErrorKind> {
    match value {
        ConfigValue::Null if !limits.null => Err(RenderErrorKind::Null),
        ConfigValue::Int(int) => check_int(limits.ints, *int),
        ConfigValue::Float(float) => check_float(limits, *float),
        ConfigValue::Array(items) => check_items(limits, items, path),
        ConfigValue::Table(entries) => check_entries(limits, entries, path),
        _ => Ok(()),
    }
}

fn check_float(limits: Limits, float: f64) -> Result<(), RenderErrorKind> {
    if !float.is_finite() && !limits.non_finite {
        return Err(RenderErrorKind::NonFiniteFloat);
    }

    if float.is_finite() && !limits.integral_floats && float.fract() == 0.0 {
        return Err(INTEGRAL_FLOAT);
    }

    Ok(())
}

fn check_items<'a>(
    limits: Limits,
    items: &'a [ConfigValue],
    path: &mut Vec<Step<'a>>,
) -> Result<(), RenderErrorKind> {
    for (index, item) in items.iter().enumerate() {
        path.push(Step::Index(index));
        check_node(limits, item, path)?;
        path.pop();
    }

    Ok(())
}

fn check_entries<'a>(
    limits: Limits,
    entries: &'a [(String, ConfigValue)],
    path: &mut Vec<Step<'a>>,
) -> Result<(), RenderErrorKind> {
    for (index, (key, item)) in entries.iter().enumerate() {
        path.push(Step::Key(key));

        if entries[..index].iter().any(|(earlier, _)| earlier == key) {
            return Err(RenderErrorKind::DuplicateKey);
        }

        check_node(limits, item, path)?;
        path.pop();
    }

    Ok(())
}

/// Checks that `int` is within `range`. A range aquifer does not know is taken as the narrowest,
/// so an integer is refused rather than possibly changed.
fn check_int(range: IntRange, int: i128) -> Result<(), RenderErrorKind> {
    let fits_i64 = i64::try_from(int).is_ok();
    let (fits, range) = match range {
        IntRange::I128 => return Ok(()),
        IntRange::I64OrU64 => (fits_i64 || u64::try_from(int).is_ok(), "i64 or u64"),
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
