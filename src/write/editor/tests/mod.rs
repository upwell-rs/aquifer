//! Applying edits with the format that writes a file, and what a refused edit may say.

mod errors;
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
mod formats;

use serde::de::DeserializeOwned;

use super::*;
use crate::ConfigValue;
use crate::format::{Cons, Decode, Document, Edit, Enabled, Format, FormatId, Nil, Node, Value};

/// Defines a format whose document ignores every edit and writes the format's id, so a test can
/// tell which format of a set edited a text.
macro_rules! named {
    ($($name:ident = $id:literal),+ $(,)?) => {
        $(
            #[doc = concat!("The test format `", $id, "`.")]
            struct $name;

            impl Format for $name {
                const ID: FormatId = FormatId::new($id);
            }

            impl<T: DeserializeOwned> Decode<T> for $name {
                fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
                    Err(FormatError::unsupported(Self::ID))
                }
            }

            impl Edit for $name {
                type Document = Fixed;

                fn open(_text: &str) -> Result<Self::Document, FormatError> {
                    Ok(Fixed($id))
                }
            }
        )+
    };
}

named!(Alpha = "alpha", Beta = "beta", Gamma = "gamma");

/// A document that is one fixed text, whatever its edits.
struct Fixed(&'static str);

impl Document for Fixed {
    fn set(&mut self, _path: &[&str], _value: &Value) -> Result<(), FormatError> {
        Ok(())
    }

    fn remove(&mut self, _path: &[&str]) -> Result<bool, FormatError> {
        Ok(true)
    }

    fn finish(self) -> Result<String, FormatError> {
        Ok(self.0.to_string())
    }
}

/// Edits that set the dotted `path` to `value`.
fn set(path: &str, value: &ConfigValue) -> Edits {
    let segments: Vec<&str> = path.split('.').collect();
    let mut edits = Edits::new();

    edits
        .set(&segments, &Node(value))
        .expect("the value is recorded");

    edits
}

/// What an empty edit of a target written with `format` gives with the set `S`.
fn editor<S: EditSet>(format: FormatId) -> Result<String, WriteErrorKind> {
    apply::<S>(&WriteTarget::new("config", format), "", &Edits::new())
        .map_err(WriteError::into_kind)
}

#[test]
fn the_format_with_the_targets_id_edits_it() {
    let edited = [
        editor::<Cons<Alpha, Cons<Beta, Nil>>>(Beta::ID),
        editor::<Cons<Beta, Cons<Alpha, Nil>>>(Beta::ID),
        editor::<(Alpha, Gamma, Beta)>(Beta::ID),
        editor::<Beta>(Beta::ID),
    ];

    for text in edited {
        assert_eq!(text.expect("the set holds the format"), "beta");
    }
}

#[test]
fn an_id_outside_the_set_is_refused_with_the_file_and_the_format() {
    let unknown = FormatId::new("no-such-format");
    let refused = [
        (editor::<(Alpha, Beta)>(Gamma::ID), Gamma::ID),
        (editor::<Alpha>(Beta::ID), Beta::ID),
        (editor::<Nil>(Alpha::ID), Alpha::ID),
        (editor::<Enabled>(unknown), unknown),
    ];

    for (result, id) in refused {
        let error = result.expect_err("no format of the set has the id");

        assert!(
            matches!(
                &error,
                WriteErrorKind::NotInSet { path, format }
                    if path.ends_with("config") && *format == id
            ),
            "{error:?}"
        );
    }
}
