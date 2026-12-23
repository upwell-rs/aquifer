//! The serde writer every built-in format renders through, and what it does with a failure.

use super::fixtures::table;
use crate::ConfigValue;
use crate::format::render::limits::{Ints, Limits};
use crate::format::render::writer::render_with;
use crate::format::{FormatId, RenderErrorKind};

const ANYTHING: Limits = Limits {
    null: true,
    ints: Ints::I64OrU64,
    non_finite: true,
    integral_floats: true,
    root_table: false,
};

#[test]
fn a_writer_error_is_reported_at_the_root_without_its_message() {
    let format = FormatId::new("test");
    let tree = table(vec![("token", ConfigValue::Int(1))]);

    let error = render_with(format, &ANYTHING, &tree, |_| {
        Err::<String, _>("rejected the value s3cr3t")
    })
    .expect_err("the writer fails");

    assert_eq!(error.format(), format);
    assert_eq!(error.path(), "");
    assert!(matches!(error.kind(), RenderErrorKind::Unsupported(_)));
    assert!(!error.to_string().contains("s3cr3t"), "{error}");
    assert!(error.to_string().contains("at the root"), "{error}");
}

#[test]
fn the_limits_run_before_the_writer() {
    let format = FormatId::new("test");
    let tree = table(vec![("gap", ConfigValue::Null)]);
    let no_null = Limits {
        null: false,
        ..ANYTHING
    };

    let error = render_with(format, &no_null, &tree, |_| -> Result<String, ()> {
        panic!("the writer must not run on a refused tree")
    })
    .expect_err("null is refused");

    assert_eq!(error.path(), "gap");
    assert_eq!(error.kind(), RenderErrorKind::Null);
}

#[test]
fn a_writer_receives_the_tree_and_its_output_is_the_rendering() {
    let format = FormatId::new("test");
    let tree = table(vec![("a", ConfigValue::Int(1))]);

    let rendered = render_with(format, &ANYTHING, &tree, |node| {
        Ok::<_, ()>(format!("{:?}", node.0))
    });

    assert_eq!(rendered, Ok(format!("{tree:?}")));
}
