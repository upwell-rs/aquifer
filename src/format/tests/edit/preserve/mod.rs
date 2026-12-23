//! The preserving editors: an edit changes only what it names, and the edited text reads back as
//! the file's tree with the edits applied.

#[cfg(any(feature = "json", feature = "json5", feature = "sonic-rs"))]
mod json;
#[cfg(feature = "toml")]
mod toml;
#[cfg(feature = "yaml")]
mod yaml;

use crate::ConfigValue;
use crate::format::{ConfigFormats, Document, Edit, parse, surgery};
use crate::write::{WriteError, same_tree};

/// One edit of a test.
enum Op<'a> {
    Set(&'a str, ConfigValue),
    Remove(&'a str),
}

fn str(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

/// The tree `F` reads from `text`, an empty table for an empty text.
fn tree<F: Edit + ConfigFormats>(text: &str) -> ConfigValue {
    if text.trim().is_empty() {
        return ConfigValue::Table(Vec::new());
    }

    parse::<F>(text).expect("the fixture is valid")
}

/// Applies `ops` to `text` with `F`'s editor and returns the edited text, after checking that it
/// reads back as the file's tree with the same edits applied.
fn edited<F: Edit + ConfigFormats>(text: &str, ops: Vec<Op<'_>>) -> String {
    let mut document = F::open(text).expect("the fixture opens");
    let mut expected = tree::<F>(text);

    for op in ops {
        match op {
            Op::Set(path, value) => {
                let segments: Vec<&str> = path.split('.').collect();

                document.set(&segments, &value).expect("the set applies");
                surgery::set(&mut expected, &segments, value).expect("a table path");
            }
            Op::Remove(path) => {
                let segments: Vec<&str> = path.split('.').collect();

                assert!(document.remove(&segments).expect("the remove applies"));
                assert!(surgery::remove(&mut expected, &segments));
            }
        }
    }

    let written = document.finish().expect("the document writes");
    let read = parse::<F>(&written).expect("the edited text reads back");

    assert!(same_tree(&read, &expected), "{}: {written}", F::ID);

    written
}

/// The error of setting `path` to `value` in `text` with `F`'s editor.
fn set_error<F: Edit>(text: &str, path: &str, value: &ConfigValue) -> WriteError {
    let segments: Vec<&str> = path.split('.').collect();
    let mut document = F::open(text).expect("the fixture opens");

    document
        .set(&segments, value)
        .expect_err("the set is refused")
}
