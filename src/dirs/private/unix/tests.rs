use std::path::{Path, PathBuf};

use super::*;

const SELF: u32 = 1000;
const OTHER: u32 = 1001;

fn entry(uid: u32, mode: u32) -> Entry {
    Entry { uid, mode }
}

#[test]
fn ancestors_owned_by_root_or_this_user_are_trusted() {
    let trusted = [
        ("root, 0755", entry(ROOT, 0o755)),
        ("root sticky, 1777", entry(ROOT, 0o1777)),
        ("this user, 0755", entry(SELF, 0o755)),
        ("this user sticky, 1777", entry(SELF, 0o1777)),
    ];

    for (case, ancestor) in trusted {
        assert_eq!(check_ancestor(ancestor, SELF), Ok(()), "{case}");
    }
}

#[test]
fn ancestors_another_user_owns_are_rejected_even_when_sticky() {
    let foreign = [
        ("other, 0755", entry(OTHER, 0o755)),
        ("other, 0700", entry(OTHER, 0o700)),
        ("other sticky, 1777", entry(OTHER, 0o1777)),
    ];

    for (case, ancestor) in foreign {
        assert!(check_ancestor(ancestor, SELF).is_err(), "{case}");
    }
}

#[test]
fn ancestors_writable_by_others_without_the_sticky_bit_are_rejected() {
    let writable = [
        ("root, 0777", entry(ROOT, 0o777)),
        ("this user, 0775", entry(SELF, 0o775)),
    ];

    for (case, ancestor) in writable {
        assert!(check_ancestor(ancestor, SELF).is_err(), "{case}");
    }
}

#[test]
fn a_relative_path_is_checked_from_the_filesystem_root() {
    let relative = Path::new("app/state");
    let absolute = std::path::absolute(relative).expect("resolve against the working directory");

    let prefixes = prefixes(relative).expect("list prefixes");

    assert_eq!(prefixes.first(), Some(&PathBuf::from("/")));
    assert_eq!(prefixes.last(), Some(&absolute));
}
