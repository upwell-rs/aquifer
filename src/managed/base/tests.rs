//! `Defaults`: a base tree from a static or parsed file. The base slot's behaviour in a manager
//! is in [`slot`].

mod slot;

use super::*;
use crate::StaticValue;
use crate::sources::tests::{Lines, table};

static STATIC_TREE: StaticValue = StaticValue::Table(&[("password", StaticValue::Str("hunter2"))]);

static STATIC: Defaults = Defaults::from_static("defaults.toml", &STATIC_TREE);

#[test]
fn parse_custom_format() {
    let defaults = Defaults::parse::<Lines>("defaults.lines", "host = example\nport = 1\n")
        .expect("the document parses");

    assert_eq!(defaults.label(), "defaults.lines");
    assert_eq!(
        *defaults.tree(),
        table(&[("host", "example"), ("port", "1")])
    );
}

#[cfg(feature = "toml")]
#[test]
fn parse_reports_origin() {
    use crate::managed::ConfigErrorKind;
    use crate::{TemplateError, TemplateErrorKind};

    let error = Defaults::parse::<crate::Toml>("defaults.toml", "a = ")
        .expect_err("the document does not parse");

    let ConfigErrorKind::Parse { origin, source } = error.kind() else {
        panic!("expected a parse error, got {error:?}");
    };
    assert_eq!(*origin, Origin::Memory("defaults.toml".into()));
    assert!(matches!(source, TemplateError::Bare(_)), "{source:?}");
    assert!(
        matches!(source.kind(), TemplateErrorKind::Syntax(_)),
        "{source:?}"
    );
}

#[cfg(feature = "json")]
#[test]
fn non_table_root_is_rejected() {
    use crate::managed::ConfigErrorKind;
    use crate::{TemplateError, TemplateErrorKind};

    let error = Defaults::parse::<crate::Json>("defaults.json", "[1]")
        .expect_err("an array root is not a base");

    let ConfigErrorKind::Parse { origin, source } = error.kind() else {
        panic!("expected a parse error, got {error:?}");
    };
    assert_eq!(*origin, Origin::Memory("defaults.json".into()));
    assert!(matches!(source, TemplateError::Bare(_)), "{source:?}");
    assert!(
        matches!(source.kind(), TemplateErrorKind::Message(_)),
        "{source:?}"
    );
    assert!(!error.to_string().contains('1'), "{error}");
}

#[test]
fn debug_hides_values() {
    let parsed = Defaults::parse::<Lines>("defaults.lines", "password = hunter2\n")
        .expect("the document parses");

    let shown = [format!("{parsed:?}"), format!("{STATIC:?}")];

    for shown in shown {
        assert!(shown.contains("defaults."), "{shown}");
        assert!(!shown.contains("hunter2"), "{shown}");
    }
}

#[test]
fn a_static_tree_converts_and_keeps_its_label() {
    let copy = Defaults::from(&STATIC);

    assert_eq!(copy.label(), "defaults.toml");
    assert_eq!(*copy.tree(), table(&[("password", "hunter2")]));
}

#[test]
fn a_base_layer_is_a_memory_origin_named_by_the_label() {
    let layer = BaseLayer::new(&STATIC);

    assert_eq!(layer.origin(), &Origin::Memory("defaults.toml".into()));
    assert_eq!(layer.tree(), &table(&[("password", "hunter2")]));
}
