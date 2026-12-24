//! What a write error shows, and that it never has a source that could quote the file.

use std::error::Error;
use std::mem::size_of;

use super::{WriteError, WriteErrorKind};
use crate::format::{FormatError, FormatId, RenderError, RenderErrorKind};

#[test]
fn a_write_error_is_one_pointer_wide() {
    assert_eq!(size_of::<WriteError>(), size_of::<usize>());
    assert_eq!(size_of::<Result<(), WriteError>>(), size_of::<usize>());
}

#[test]
fn a_write_error_shows_and_chains_its_kind() {
    let error = WriteError::from(WriteErrorKind::Parse {
        path: "app/config.toml".into(),
        source: crate::TemplateError::at("", crate::TemplateErrorKind::UnterminatedPlaceholder),
    });

    assert_eq!(error.to_string(), "failed to parse 'app/config.toml'");
    assert!(error.source().is_some());
    assert!(matches!(
        error.kind(),
        WriteErrorKind::Parse { path, .. } if path.ends_with("config.toml")
    ));
    assert!(matches!(error.into_kind(), WriteErrorKind::Parse { .. }));
}

#[test]
fn a_render_error_shows_through_unchanged() {
    let render = RenderError::new(FormatId::new("toml"), "a.b", RenderErrorKind::Null);
    let error = WriteError::from(WriteErrorKind::from(render.clone()));

    assert_eq!(error.to_string(), render.to_string());
    assert!(matches!(error.kind(), WriteErrorKind::Render(inner) if *inner == render));
}

#[test]
fn an_edit_error_shows_the_formats_error_and_has_no_source() {
    let edit = FormatError::data(FormatId::new("toml"))
        .with_path("a.b")
        .with_reason("the format has no null");
    let shown = edit.to_string();
    let error = WriteError::from(WriteErrorKind::Edit(edit));

    assert_eq!(error.to_string(), shown);
    assert!(shown.contains("a.b") && shown.contains("the format has no null"));
    assert!(error.source().is_none());
}

#[test]
fn messages_name_the_path_and_the_ancestor() {
    let cases = [
        (
            WriteErrorKind::NotATable {
                path: "a.b.c".to_string(),
                at: "a.b".to_string(),
            },
            "cannot write 'a.b.c': 'a.b' is not a table",
        ),
        (
            WriteErrorKind::Secret {
                path: "db.password".to_string(),
            },
            "'db.password' holds a secret and cannot be written",
        ),
        (
            WriteErrorKind::Templated {
                path: "theme".to_string(),
            },
            "'theme' is a placeholder template in the file",
        ),
    ];

    for (kind, message) in cases {
        assert_eq!(WriteError::from(kind).to_string(), message);
    }
}
