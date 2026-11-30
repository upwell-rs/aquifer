use std::path::{Path, PathBuf};

use super::{AppLayout, DirKind, Directories, DirectoriesError, Layout, Native, Xdg};
use crate::Resolver;

/// A layout with only the required directories, so every optional one falls back.
#[derive(Clone, Debug)]
struct Minimal(PathBuf);

impl Layout for Minimal {
    fn config(&self) -> PathBuf {
        self.0.join("conf")
    }

    fn data(&self) -> PathBuf {
        self.0.join("share")
    }

    fn cache(&self) -> PathBuf {
        self.0.join("cached")
    }
}

#[test]
fn a_rooted_layout_puts_every_kind_under_its_label() {
    let root = PathBuf::from("/srv/app");

    let dirs = Directories::from_path(&root);

    for kind in DirKind::ALL {
        assert_eq!(dirs.path(kind), root.join(kind.label()), "{kind:?}");
    }

    assert_eq!(dirs.config_dir(), root.join("config"));
    assert_eq!(dirs.layout().secure_root(), Some(root.as_path()));
}

#[test]
fn entries_list_every_kind_in_order() {
    let dirs = Directories::from_path("/srv/app");

    let labels: Vec<&str> = dirs.entries().map(|(label, _)| label).collect();

    assert_eq!(
        labels,
        ["config", "data", "cache", "state", "runtime", "tmp"]
    );
}

#[test]
fn the_resolver_answers_every_listed_label() {
    let dirs = Directories::from_path("/srv/app");

    let resolver = dirs.resolver();

    for (label, path) in dirs.entries() {
        let resolved = resolver
            .resolve(&format!("@{label}"))
            .expect("the directories resolver never fails");

        assert_eq!(
            resolved.as_deref(),
            Some(path.to_string_lossy().as_ref()),
            "{label}"
        );
    }
}

#[test]
fn a_layout_without_state_or_runtime_falls_back_to_data_and_cache() {
    let root = PathBuf::from("/opt/app");

    let dirs = Directories::new(Minimal(root.clone()));

    assert_eq!(dirs.path(DirKind::Config), root.join("conf"));
    assert_eq!(
        dirs.path(DirKind::State),
        root.join("share"),
        "state falls back to data"
    );
    assert_eq!(
        dirs.path(DirKind::Runtime),
        root.join("cached"),
        "runtime falls back to cache"
    );
    assert_eq!(
        dirs.path(DirKind::Tmp),
        std::env::temp_dir(),
        "tmp defaults to the system temp dir"
    );
    assert_eq!(dirs.layout().secure_root(), None);
}

#[test]
fn only_tmp_is_not_private() {
    let private: Vec<DirKind> = DirKind::ALL
        .into_iter()
        .filter(|kind| kind.is_private())
        .collect();

    assert_eq!(
        private,
        [
            DirKind::Config,
            DirKind::Data,
            DirKind::Cache,
            DirKind::State,
            DirKind::Runtime
        ]
    );
}

/// Asserts that every app layout rejects `name` in each project field.
fn assert_rejected<L: AppLayout + std::fmt::Debug>(name: &str) {
    let cases = [
        ("application", L::from_project("", "", name)),
        ("organization", L::from_project("", name, "app")),
        ("qualifier", L::from_project(name, "", "app")),
    ];

    for (field, result) in cases {
        if name.is_empty() && field != "application" {
            assert!(result.is_ok(), "an empty {field} is allowed: {result:?}");

            continue;
        }

        assert_eq!(
            result.expect_err("an invalid name must be rejected"),
            DirectoriesError::InvalidName {
                field,
                value: name.to_string()
            },
        );
    }
}

#[test]
fn invalid_project_names_are_rejected() {
    for name in ["", ".", "..", "a/b", "a\\b", "../escape"] {
        assert_rejected::<Native>(name);
        assert_rejected::<Xdg>(name);
    }
}

#[cfg(windows)]
#[test]
fn names_with_a_windows_drive_prefix_are_rejected() {
    for name in ["C:escape", "C:"] {
        assert_rejected::<Native>(name);
        assert_rejected::<Xdg>(name);
    }
}

#[test]
fn for_app_is_from_project_with_only_an_application() {
    let from_app = Directories::<Xdg>::for_app("frobnicator").expect("resolve xdg dirs");
    let from_project =
        Directories::<Xdg>::from_project("", "", "frobnicator").expect("resolve xdg dirs");

    assert_eq!(
        from_app.entries().collect::<Vec<_>>(),
        from_project.entries().collect::<Vec<_>>()
    );
}

#[test]
fn the_xdg_layout_names_every_app_directory_after_the_unixy_application_name() {
    let dirs = Directories::<Xdg>::from_project("org", "Acme Corp", "Frobnicator Plus")
        .expect("resolve xdg dirs");

    for kind in [
        DirKind::Config,
        DirKind::Data,
        DirKind::Cache,
        DirKind::State,
    ] {
        assert_eq!(
            dirs.path(kind).file_name().and_then(|name| name.to_str()),
            Some("frobnicator-plus"),
            "{kind:?}"
        );
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
#[test]
fn the_native_layout_is_xdg_on_other_unixes() {
    let native = Directories::<Native>::for_app("frobnicator").expect("resolve native dirs");
    let xdg = Directories::<Xdg>::for_app("frobnicator").expect("resolve xdg dirs");

    assert_eq!(
        native.entries().collect::<Vec<_>>(),
        xdg.entries().collect::<Vec<_>>()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_native_layout_uses_library_folders_named_by_bundle_id_on_macos() {
    let home = std::env::home_dir().expect("a home directory");

    let dirs = Directories::<Native>::from_project("org", "Acme Corp", "Frobnicator")
        .expect("resolve native dirs");

    assert_eq!(
        dirs.config_dir(),
        home.join("Library/Preferences/org.acme-corp.Frobnicator")
    );
    assert_eq!(
        dirs.path(DirKind::Data),
        home.join("Library/Application Support/org.acme-corp.Frobnicator")
    );
    assert_eq!(
        dirs.path(DirKind::Cache),
        home.join("Library/Caches/org.acme-corp.Frobnicator")
    );
    assert_eq!(
        dirs.path(DirKind::State),
        dirs.path(DirKind::Data),
        "macOS has no state dir"
    );
    assert_eq!(
        dirs.path(DirKind::Runtime),
        dirs.path(DirKind::Cache),
        "macOS has no runtime dir"
    );
}

#[cfg(windows)]
#[test]
fn the_native_layout_uses_known_folders_on_windows() {
    let dirs = Directories::<Native>::from_project("org", "Acme", "Frobnicator")
        .expect("resolve native dirs");

    let app = Path::new("Acme").join("Frobnicator");

    assert!(
        dirs.config_dir().ends_with(app.join("config")),
        "{}",
        dirs.config_dir().display()
    );
    assert!(dirs.path(DirKind::Data).ends_with(app.join("data")));
    assert!(dirs.path(DirKind::Cache).ends_with(app.join("cache")));
    assert_eq!(
        dirs.path(DirKind::State),
        dirs.path(DirKind::Data),
        "Windows has no state dir"
    );
    assert_eq!(
        dirs.path(DirKind::Runtime),
        dirs.path(DirKind::Cache),
        "Windows has no runtime dir"
    );
}

#[test]
fn directories_report_paths_by_reference() {
    let dirs = Directories::from_path("/srv/app");

    let runtime: &Path = dirs.path(DirKind::Runtime);

    assert!(runtime.ends_with("runtime"));
}
