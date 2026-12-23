//! A removal the file's editor refuses fails when it is made, and leaves the edit as it was.

use tempfile::TempDir;

use super::{reloader, text};
use crate::Yaml;
use crate::sources::File;
use crate::sources::tests::write;
use crate::write::{WriteError, WriteErrorKind};

#[test]
fn a_removal_the_editor_refuses_is_taken_back() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config", "a: &x 1\nb: *x\n");
    let reloader = reloader::<Yaml>(File::new(&path, Yaml).writable());

    reloader
        .edit_file(|file| {
            let refused = file.remove("a").expect_err("`b` reads the anchor of `a`");

            assert!(
                matches!(refused.kind(), WriteErrorKind::Edit(edit) if edit.path() == Some("a")),
                "{refused:?}"
            );
            assert!(file.get("a").is_some(), "the removal is taken back");
            assert!(!file.remove("absent")?, "an absent key records nothing");

            file.set("c", &2)?;

            Ok::<_, WriteError>(())
        })
        .expect("the later set commits");

    assert_eq!(text(&path), "a: &x 1\nb: *x\nc: 2\n");
}
