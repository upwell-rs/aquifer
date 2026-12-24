//! `defaults!` expansion against files in a temporary manifest directory: the emitted tree, the
//! format choice, and every error, none of which quotes the file.

use std::fs;

use proc_macro2::TokenStream;
use quote::quote;
use tempfile::TempDir;

use super::*;
use crate::root::Root;

/// A secret-looking value planted in broken files: no error may quote it.
const PLANTED: &str = "hunter2";

/// The expansion of `defaults!(#file #(, #extra)*)` with `text` written to `file` in a fresh
/// manifest directory, or no file at all when `text` is `None`.
fn expand_with(file: &str, text: Option<&str>, extra: TokenStream) -> syn::Result<TokenStream> {
    let manifest_dir = TempDir::new().expect("a temporary manifest directory");

    if let Some(text) = text {
        fs::write(manifest_dir.path().join(file), text).expect("the file is written");
    }

    let args: DefaultsArgs = syn::parse2(quote!(#file #extra)).expect("the arguments parse");

    expand(args, manifest_dir.path())
}

/// The expansion of `file` holding `text`, which must succeed.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "json5",
    feature = "sonic-rs"
))]
fn expanded(file: &str, text: &str, extra: TokenStream) -> String {
    let tokens = expand_with(file, Some(text), extra).expect("the file expands");

    compact(&tokens)
}

/// The error message of expanding `file` holding `text`, which must fail without quoting the
/// planted value.
fn error_of(file: &str, text: Option<&str>, extra: TokenStream) -> String {
    let message = expand_with(file, text, extra)
        .expect_err("the expansion fails")
        .to_string();

    assert!(!message.contains(PLANTED), "{message}");

    message
}

/// `tokens` without whitespace, so expectations don't depend on token spacing.
fn compact(tokens: &TokenStream) -> String {
    tokens.to_string().split_whitespace().collect()
}

/// The emitted `StaticValue` of one value, compacted.
fn emitted(value: &ConfigValue) -> String {
    compact(&emit::Emitter::new(&Root::new(None)).value(value))
}

#[cfg(all(feature = "json", feature = "float_roundtrip"))]
#[test]
fn a_long_json_float_is_embedded_exactly() {
    let tokens = expanded(
        "defaults.json",
        "{\"ratio\": 0.9452706955539223}",
        quote!(, format = Json),
    );

    assert!(tokens.contains("0.9452706955539223f64"), "{tokens}");
}

#[cfg(feature = "toml")]
#[test]
fn expands_table() {
    let tokens = expanded(
        "defaults.toml",
        "name = \"${HOME}/x\"\nport = \"${PORT:8080}\"\nprice = \"$${X}\"\non = true\n\n[server]\nhosts = [\"a\", \"b\"]\n",
        quote!(),
    );

    assert!(
        tokens.contains("::core::include_bytes!"),
        "the file is tracked: {tokens}"
    );
    assert!(
        tokens.contains("::aquifer::Defaults::from_static(\"defaults.toml\",TREE)"),
        "{tokens}"
    );
    assert!(
        tokens.contains(
            "&::aquifer::StaticValue::Table(&[(\"name\",::aquifer::StaticValue::Str(\"${HOME}/x\")),\
             (\"on\",::aquifer::StaticValue::Bool(true)),\
             (\"port\",::aquifer::StaticValue::Str(\"${PORT:8080}\")),\
             (\"price\",::aquifer::StaticValue::Str(\"$${X}\")),\
             (\"server\",::aquifer::StaticValue::Table(&[(\"hosts\",::aquifer::StaticValue::Array(&[\
             ::aquifer::StaticValue::Str(\"a\"),::aquifer::StaticValue::Str(\"b\")]))]))])"
        ),
        "{tokens}"
    );
}

#[cfg(feature = "toml")]
#[test]
fn crate_path_roots_every_item() {
    let tokens = expanded("d.toml", "a = 1", quote!(, crate = ::my::aq));

    assert!(
        tokens.contains("::my::aq::Defaults::from_static"),
        "{tokens}"
    );
    assert!(tokens.contains("::my::aq::StaticValue::Int(1)"), "{tokens}");
    assert!(!tokens.contains("::aquifer::"), "{tokens}");
}

#[cfg(feature = "toml")]
#[test]
fn the_tracked_path_is_absolute() {
    let tokens = expand_with("d.toml", Some("a = 1"), quote!()).expect("the file expands");
    let tokens = tokens.to_string();
    let start = tokens
        .find("include_bytes !")
        .expect("include_bytes! is emitted");
    let literal = tokens[start..]
        .split('"')
        .nth(1)
        .expect("include_bytes! takes a string literal");

    assert!(
        std::path::Path::new(&literal.replace("\\\\", "\\")).is_absolute(),
        "{literal}"
    );
    assert!(literal.ends_with("d.toml"), "{literal}");
}

#[test]
fn emits_numeric_edges() {
    let edges = [
        (
            ConfigValue::Float(f64::INFINITY),
            "Float(::core::primitive::f64::INFINITY)",
        ),
        (
            ConfigValue::Float(f64::NEG_INFINITY),
            "Float(::core::primitive::f64::NEG_INFINITY)",
        ),
        (
            ConfigValue::Float(f64::NAN),
            "Float(::core::primitive::f64::NAN)",
        ),
        (
            ConfigValue::Int(i128::from(u64::MAX)),
            "Int(18446744073709551615)",
        ),
        (ConfigValue::Int(-5), "Int(-5)"),
        (
            ConfigValue::Int(i128::MIN),
            "Int(-170141183460469231731687303715884105728)",
        ),
    ];

    for (value, expected) in &edges {
        assert_eq!(
            emitted(value),
            format!("::aquifer::StaticValue::{expected}")
        );
    }

    #[cfg(feature = "yaml")]
    assert_parsed_edges(
        "d.yaml",
        "big: 18446744073709551615\ninf: .inf\nninf: -.inf\nnan: .nan\n",
        quote!(),
        &["big", "inf", "ninf", "nan"],
    );
    #[cfg(feature = "json")]
    assert_parsed_edges(
        "d.json",
        r#"{"big": 18446744073709551615}"#,
        quote!(, format = Json),
        &["big"],
    );
    #[cfg(feature = "sonic-rs")]
    assert_parsed_edges(
        "d.json",
        r#"{"big": 18446744073709551615}"#,
        quote!(, format = SonicJson),
        &["big"],
    );
    #[cfg(feature = "toml")]
    assert_parsed_edges(
        "d.toml",
        "inf = inf\nninf = -inf\nnan = nan\n",
        quote!(),
        &["inf", "ninf", "nan"],
    );
}

/// Asserts each of `keys`, a numeric edge that `text` sets, is emitted as the tokens of its
/// value.
#[cfg(any(
    feature = "toml",
    feature = "yaml",
    feature = "json",
    feature = "sonic-rs"
))]
fn assert_parsed_edges(file: &str, text: &str, extra: TokenStream, keys: &[&str]) {
    let tokens = expanded(file, text, extra);

    for key in keys {
        let value = match *key {
            "big" => "Int(18446744073709551615)",
            "inf" => "Float(::core::primitive::f64::INFINITY)",
            "ninf" => "Float(::core::primitive::f64::NEG_INFINITY)",
            "nan" => "Float(::core::primitive::f64::NAN)",
            other => panic!("no expected tokens for {other}"),
        };

        assert!(
            tokens.contains(&format!("(\"{key}\",::aquifer::StaticValue::{value})")),
            "{file}: {key} in {tokens}"
        );
    }
}

#[test]
fn finite_floats_are_emitted_exactly() {
    let floats = [
        0.1,
        -1.5,
        1e300,
        -1e-300,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        -0.0,
        0.0,
        1.0 / 3.0,
    ];

    for float in floats {
        let tokens = emitted(&ConfigValue::Float(float));
        let literal = tokens
            .strip_prefix("::aquifer::StaticValue::Float(")
            .and_then(|rest| rest.strip_suffix("f64)"))
            .expect("a suffixed float literal");
        let (negative, magnitude) = match literal.strip_prefix('-') {
            Some(magnitude) => (true, magnitude),
            None => (false, literal),
        };
        let magnitude: f64 = magnitude.parse().expect("the literal is a float");
        let read = if negative { -magnitude } else { magnitude };

        assert_eq!(read.to_bits(), float.to_bits(), "{float} as {tokens}");
    }
}

#[cfg(feature = "toml")]
#[test]
fn syntax_error_has_line_and_column() {
    let message = error_of(
        "defaults.toml",
        Some(&format!("a = 1\npassword = {PLANTED}\n")),
        quote!(),
    );

    assert!(
        message.starts_with("defaults.toml:2:12: toml syntax error"),
        "{message}"
    );
}

#[cfg(feature = "toml")]
#[test]
fn placeholder_error_names_key() {
    let message = error_of(
        "defaults.toml",
        Some(&format!("[db]\nurl = \"{PLANTED}${{a\"\n")),
        quote!(),
    );

    assert_eq!(
        message,
        "defaults.toml: at 'db.url': unterminated placeholder: expected '}' to close '${'"
    );
}

#[test]
fn unknown_extension_names_features() {
    let unknown = error_of("defaults.ini", Some("a = 1"), quote!());
    let none = error_of("defaults", Some("a = 1"), quote!());
    let off = [
        ("d.toml", "`toml`", cfg!(feature = "toml")),
        ("d.yml", "`yaml`", cfg!(feature = "yaml")),
        (
            "d.json",
            "`sonic-rs` or `json` or `json5`",
            cfg!(any(
                feature = "json",
                feature = "json5",
                feature = "sonic-rs"
            )),
        ),
        ("d.json5", "`json5`", cfg!(feature = "json5")),
        ("d.ron", "`ron`", cfg!(feature = "ron")),
    ];

    assert!(
        unknown.starts_with("no built-in format reads `.ini` files"),
        "{unknown}"
    );
    assert!(none.starts_with("the file has no extension"), "{none}");

    for (file, features, compiled) in off {
        if compiled {
            continue;
        }

        let message = error_of(file, None, quote!());
        let extension = file.trim_start_matches("d");

        assert_eq!(
            message,
            format!("`{extension}` files need aquifer's {features} feature")
        );
    }
}

#[cfg(feature = "json5")]
#[test]
fn format_override() {
    let tokens = expanded(
        "defaults.conf",
        "{a: 1, // a comment\n}",
        quote!(, format = Json5),
    );

    assert!(
        tokens.contains("(\"a\",::aquifer::StaticValue::Int(1))"),
        "{tokens}"
    );
}

#[cfg(feature = "json5")]
#[test]
fn a_json_file_is_read_by_json5() {
    let tokens = expanded("defaults.json", "{a: 1, // a comment\n}", quote!());

    assert!(
        tokens.contains("(\"a\",::aquifer::StaticValue::Int(1))"),
        "{tokens}"
    );
}

#[test]
fn format_override_rejects_unknown_and_disabled_formats() {
    let unknown = error_of("d.conf", None, quote!(, format = Xml));

    assert!(
        unknown.starts_with("unknown format; expected one of `Toml`"),
        "{unknown}"
    );

    if !cfg!(feature = "ron") {
        let off = error_of("d.conf", None, quote!(, format = Ron));

        assert_eq!(off, "the `ron` format needs aquifer's `ron` feature");
    }
}

#[cfg(feature = "json")]
#[test]
fn non_table_root_is_error() {
    let message = error_of("defaults.json", Some(&format!("[\"{PLANTED}\"]")), quote!());

    assert_eq!(
        message,
        "defaults.json: the top level of the base defaults must be a table"
    );
}

#[cfg(feature = "toml")]
#[test]
fn missing_file() {
    let message = error_of("config/missing.toml", None, quote!());

    assert_eq!(
        message,
        "cannot read 'config/missing.toml' (relative to CARGO_MANIFEST_DIR): entity not found"
    );
}

#[test]
fn arguments_reject_unknown_and_repeated_keys() {
    let unknown = syn::parse2::<DefaultsArgs>(quote!("d.toml", formats = Toml));
    let repeated = syn::parse2::<DefaultsArgs>(quote!("d.toml", format = Toml, format = Yaml));
    let trailing = syn::parse2::<DefaultsArgs>(quote!("d.toml", format = Toml,));

    assert!(
        unknown
            .is_err_and(|error| error.to_string() == "expected `format = Name` or `crate = path`")
    );
    assert!(repeated.is_err_and(|error| error.to_string() == "this key is already set"));
    assert!(trailing.is_ok());
}
