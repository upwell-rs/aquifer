//! A file edit of TOML.

use super::*;
use crate::Toml;
use crate::format::parse;
use crate::write::same_tree;

const FILE: &str = "port = 8080\n\n[appearance]\nmode = \"light\"\n";

#[test]
fn a_value_toml_cannot_write_is_refused_at_its_path_and_not_recorded() {
    let target = WriteTarget::new("config.toml", Toml::ID);
    let secrets = SecretPaths::default();
    let tree = parse::<Toml>(FILE).expect("valid TOML");
    let mut edit = FileEdit::new(&target, FILE, tree, &secrets, apply::<Toml>);
    let past_i64 = u64::try_from(i64::MAX).expect("i64::MAX is positive") + 1;

    let null = kind(edit.set("appearance.theme", &None::<String>));
    let wide = kind(edit.set("port", &past_i64));

    assert!(matches!(
        null,
        WriteErrorKind::Edit(error)
            if error.path() == Some("appearance.theme")
                && error.reason() == Some("the format has no null")
    ));
    assert!(matches!(
        wide,
        WriteErrorKind::Edit(error)
            if error.path() == Some("port")
                && error.reason().is_some_and(|reason| reason.starts_with("the integer is outside"))
    ));
    assert_eq!(edit.get("appearance.theme"), None);
    assert_eq!(edit.get("port"), Some(&ConfigValue::Int(8080)));

    let (edits, _) = edit.into_parts();

    assert_eq!(recorded(&edits), "");
}

#[test]
fn a_literal_placeholder_is_written_escaped_and_reads_back_literal() {
    let target = WriteTarget::new("config.toml", Toml::ID);
    let secrets = SecretPaths::default();
    let tree = parse::<Toml>(FILE).expect("valid TOML");
    let mut edit = FileEdit::new(&target, FILE, tree, &secrets, apply::<Toml>);

    edit.set("appearance.theme", "${HOME}")
        .expect("a literal string");

    let (edits, expected) = edit.into_parts();
    let written = apply::<Toml>(&target, FILE, &edits).expect("the edit applies");
    let read = parse::<Toml>(&written).expect("the edit reads back");
    let theme = read.get_path("appearance.theme");

    assert!(written.contains("$${HOME}"), "{written}");
    assert!(
        matches!(theme, Some(ConfigValue::Str(text)) if text.as_literal() == Some("${HOME}")),
        "{theme:?}"
    );
    assert!(same_tree(&read, &expected));
}
