//! No error of an edit shows a value, the file's text or an editor's own error, and none has a
//! source that could.

use std::error::Error;
use std::fmt;

use super::*;

/// The value no error may show.
const SECRET: &str = "hunter2";

/// `error` and everything below it, shown and debugged.
fn everything(error: &(dyn Error + 'static)) -> String {
    let mut shown = String::new();
    let mut next = Some(error);

    while let Some(error) = next {
        shown.push_str(&format!("{error} {error:?} {error:#?}\n"));
        next = error.source();
    }

    shown
}

/// Asserts that no error in the chain of `error` shows the secret and that the [`FormatError`] in
/// it, which it passes to `check`, has no source.
fn assert_quiet(error: &WriteError, check: impl FnOnce(&FormatError)) {
    let shown = everything(error);

    assert!(!shown.contains(SECRET), "{shown}");

    let format = match error.kind() {
        WriteErrorKind::Edit(edit) => {
            assert!(error.source().is_none(), "{error:?}");

            edit
        }
        WriteErrorKind::Parse { path, source } => {
            assert!(path.ends_with("config"), "{path:?}");

            source
                .source()
                .and_then(|source| source.downcast_ref::<FormatError>())
                .expect("the format's error is the source")
        }
        other => panic!("not an editor's error: {other:?}"),
    };

    assert!(format.source().is_none(), "{format:?}");
    check(format);
}

/// Asserts that `F` refuses to open each of `texts`, naming the file, and to set a key below the
/// string at `password` in `valid`, all without showing the secret.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "ron",
    feature = "sonic-rs"
))]
fn assert_format<F: Edit>(valid: &str, texts: &[&str]) {
    let target = WriteTarget::new("config", F::ID);
    let secret = ConfigValue::parsed_str(SECRET).expect("a plain string");

    for text in texts {
        let error = apply::<F>(&target, text, &set("a", &secret))
            .expect_err("the text is not a document of the format");

        assert_eq!(error.to_string(), "failed to parse 'config'");

        assert_quiet(&error, |syntax| {
            assert_eq!(syntax.format(), F::ID);
            assert_eq!(syntax.kind(), FormatErrorKind::Syntax);
        });
    }

    let through = apply::<F>(&target, valid, &set("password.inner", &secret))
        .expect_err("a string is not a table");

    assert_quiet(&through, |through| {
        assert_eq!(through.format(), F::ID);
        assert_eq!(through.path(), Some("password.inner"));
        assert!(through.reason().is_some());
    });

    let wide = ConfigValue::Table(vec![
        ("near".to_string(), secret),
        ("wide".to_string(), ConfigValue::Int(i128::MAX)),
    ]);
    let wide =
        apply::<F>(&target, valid, &set("a", &wide)).expect_err("no format writes i128::MAX");

    assert_quiet(&wide, |wide| assert_eq!(wide.path(), Some("a.wide")));
    assert!(!everything(&wide).contains(&i128::MAX.to_string()));
}

#[cfg(feature = "toml")]
#[test]
fn a_toml_edit_error_is_quiet() {
    assert_format::<crate::Toml>("password = \"hunter2\"\n", &["password = hunter2"]);
}

#[cfg(feature = "yaml")]
#[test]
fn a_yaml_edit_error_is_quiet() {
    assert_format::<crate::Yaml>("password: hunter2\n", &["password: [hunter2"]);
}

#[cfg(feature = "json")]
#[test]
fn a_json_edit_error_is_quiet() {
    assert_format::<crate::Json>("{\"password\": \"hunter2\"}", &["{\"password\": hunter2}"]);
}

#[cfg(feature = "json5")]
#[test]
fn a_json5_edit_error_is_quiet() {
    assert_format::<crate::Json5>("{password: 'hunter2'}", &["{password: hunter2}"]);
}

#[cfg(feature = "sonic-rs")]
#[test]
fn a_sonic_json_edit_error_is_quiet() {
    assert_format::<crate::SonicJson>("{\"password\": \"hunter2\"}", &["{\"password\": hunter2}"]);
}

/// A RON document is refused when the parser rejects it and when the lexer does.
#[cfg(feature = "ron")]
#[test]
fn a_ron_edit_error_is_quiet() {
    assert_format::<crate::Ron>(
        "(password: \"hunter2\")",
        &["(password: \"hunter2)", "(password: 1) /* hunter2"],
    );
}

/// An editor's own error, which quotes the secret.
#[derive(Debug)]
struct Leak;

impl fmt::Display for Leak {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot write {SECRET}")
    }
}

impl Error for Leak {}

/// A format whose editor fails with a [`Leak`] as its source: at `open` for the text `"open"`,
/// at `finish` for `"finish"`, and at `set` otherwise.
struct Leaky;

impl Format for Leaky {
    const ID: FormatId = FormatId::new("leaky");
}

impl<T: DeserializeOwned> Decode<T> for Leaky {
    fn decode(_bytes: &[u8]) -> Result<T, FormatError> {
        Err(FormatError::unsupported(Self::ID))
    }
}

/// The document of [`Leaky`], with the text it opened.
struct LeakyDocument(String);

impl Document for LeakyDocument {
    fn set(&mut self, _path: &[&str], _value: &Value) -> Result<(), FormatError> {
        if self.0 == "finish" {
            return Ok(());
        }

        Err(FormatError::data(Leaky::ID)
            .with_path("a.b")
            .with_source(Leak))
    }

    fn remove(&mut self, _path: &[&str]) -> Result<bool, FormatError> {
        Ok(false)
    }

    fn finish(self) -> Result<String, FormatError> {
        Err(FormatError::data(Leaky::ID).with_source(Leak))
    }
}

impl Edit for Leaky {
    type Document = LeakyDocument;

    fn open(text: &str) -> Result<Self::Document, FormatError> {
        if text == "open" {
            return Err(FormatError::syntax(Leaky::ID).with_source(Leak));
        }

        Ok(LeakyDocument(text.to_string()))
    }
}

#[test]
fn a_custom_editors_source_never_reaches_the_caller() {
    let target = WriteTarget::new("config", Leaky::ID);
    let edits = set("a.b", &ConfigValue::Int(1));

    for text in ["open", "set", "finish"] {
        let error = apply::<Leaky>(&target, text, &edits).expect_err("the editor fails");

        assert_eq!(
            matches!(error.kind(), WriteErrorKind::Parse { .. }),
            text == "open",
            "only a text that does not open names the file: {error:?}"
        );

        assert_quiet(&error, |error| {
            assert_eq!(error.path(), (text == "set").then_some("a.b"), "{text}");
        });
    }
}
