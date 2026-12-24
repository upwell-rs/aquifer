//! The RON editor: each edit changes only its own text, keeps comments and layout, follows its
//! siblings' style, and reads back as the file's tree with the edit applied.

mod generated;
mod lex;
mod open;
mod remove;
mod set;
mod splice;

use crate::ConfigValue;
use crate::format::{Document, Edit, Ron, parse, surgery};
use crate::write::same_tree;

/// One edit at a dotted path.
enum Op<'a> {
    Set(&'a str, ConfigValue),
    Remove(&'a str),
}

fn str(raw: &str) -> ConfigValue {
    ConfigValue::parsed_str(raw).expect("a valid template")
}

fn int(int: i128) -> ConfigValue {
    ConfigValue::Int(int)
}

fn table(entries: Vec<(&str, ConfigValue)>) -> ConfigValue {
    ConfigValue::Table(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// The tree `parse::<Ron>` reads from `text`, or an empty table for a text with no value.
fn tree(text: &str) -> ConfigValue {
    parse::<Ron>(text).unwrap_or_else(|_| ConfigValue::Table(Vec::new()))
}

/// `text` with `ops` applied by the editor, after checking that it reads back as the file's
/// tree with the same edits applied, and that a removal reports what the tree holds.
fn edit(text: &str, ops: &[Op<'_>]) -> String {
    let mut expected = tree(text);
    let mut document = Ron::open(text).expect("the document opens");

    for op in ops {
        match op {
            Op::Set(path, value) => {
                let segments: Vec<&str> = path.split('.').collect();

                document.set(&segments, value).expect("the value is set");
                surgery::set(&mut expected, &segments, value.clone()).expect("a table path");
            }
            Op::Remove(path) => {
                let segments: Vec<&str> = path.split('.').collect();
                let removed = document.remove(&segments).expect("the key is removed");

                assert_eq!(removed, surgery::remove(&mut expected, &segments), "{path}");
            }
        }
    }

    let written = document.finish().expect("the edited text");
    let read = parse::<Ron>(&written).expect("the edited text reads back");

    assert!(
        same_tree(&read, &expected),
        "{written}\nread {read:?}\nexpected {expected:?}"
    );

    written
}

/// `text` with `path` set to `value`.
fn set(text: &str, path: &str, value: ConfigValue) -> String {
    edit(text, &[Op::Set(path, value)])
}

/// `text` with `path` removed.
fn remove(text: &str, path: &str) -> String {
    edit(text, &[Op::Remove(path)])
}
