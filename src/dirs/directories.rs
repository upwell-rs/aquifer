//! The resolved directories of one application.

use std::ops::Deref;
use std::path::{Path, PathBuf};

use tracing::{debug, warn};

use super::layout::{AppLayout, Layout, Native, Rooted};
use super::{DirKind, DirectoriesError, private};
use crate::DirectoriesResolver;

/// An application's directories, resolved once through the layout `L`.
///
/// Reading a path never fails or touches the filesystem; only
/// [`ensure`](Self::ensure) creates directories.
#[derive(Clone, Debug)]
pub struct Directories<L = Native> {
    layout: L,
    paths: [PathBuf; 6],
}

impl<L: Layout> Directories<L> {
    /// Resolves every directory of `layout`. A missing state directory falls back to the
    /// data directory, and a missing runtime directory to the cache directory.
    pub fn new(layout: L) -> Self {
        let data = layout.data();
        let cache = layout.cache();
        let state = layout.state().unwrap_or_else(|| data.clone());
        let runtime = layout.runtime().unwrap_or_else(|| {
            warn!(
                target: "aquifer",
                path = %cache.display(),
                "no runtime directory in this layout; using the persistent cache directory"
            );

            cache.clone()
        });
        let paths = [layout.config(), data, cache, state, runtime, layout.tmp()];

        debug!(target: "aquifer", config = %paths[0].display(), "resolved application directories");

        Self { layout, paths }
    }

    /// The layout the directories were resolved through.
    pub fn layout(&self) -> &L {
        &self.layout
    }

    /// The directory of `kind`.
    pub fn path(&self, kind: DirKind) -> &Path {
        &self.paths[kind.index()]
    }

    /// The configuration directory, where `application.<ext>` files live.
    pub fn config_dir(&self) -> &Path {
        self.path(DirKind::Config)
    }

    /// Every directory as a `(label, path)` pair, in [`DirKind::ALL`] order.
    pub fn entries(&self) -> impl Iterator<Item = (&'static str, &Path)> + '_ {
        DirKind::ALL
            .into_iter()
            .map(|kind| (kind.label(), self.path(kind)))
    }

    /// A resolver answering `${@<label>}` with these directories, for
    /// [`ConfigManager::with_resolver`](crate::ConfigManager::with_resolver).
    pub fn resolver(&self) -> DirectoriesResolver {
        DirectoriesResolver::from_entries(self.entries())
    }

    /// Creates the directory of `kind` (and its parents) if absent.
    ///
    /// A private kind (every kind but [`DirKind::Tmp`]) is created accessible to the current
    /// user only, and an existing one must already be: on unix mode `0700`, owned by the
    /// current user and not a symlink, with every ancestor owned by root or the current user
    /// and none writable by others without the sticky bit (a relative path is checked from
    /// the filesystem root through the working directory); on Windows a private DACL. An
    /// existing directory that fails the check is an error and is left unchanged. The layout's
    /// [`secure_root`](Layout::secure_root) is secured first for every kind, tmp included, so
    /// creating tmp never leaves the root with default permissions.
    pub fn ensure(&self, kind: DirKind) -> std::io::Result<EnsuredDir> {
        let path = self.path(kind);
        let mut guards = Vec::with_capacity(2);

        debug!(target: "aquifer", path = %path.display(), "ensuring directory exists");

        if let Some(root) = self.layout.secure_root() {
            guards.push(private::ensure_private_directory(root)?);
        }

        if !kind.is_private() {
            std::fs::create_dir_all(path)?;

            return Ok(EnsuredDir::new(path.to_path_buf(), guards));
        }

        guards.push(private::ensure_private_directory(path)?);

        Ok(EnsuredDir::new(path.to_path_buf(), guards))
    }
}

impl<L: AppLayout> Directories<L> {
    /// The directories of `application`, with no qualifier or organization.
    pub fn for_app(application: &str) -> Result<Self, DirectoriesError> {
        Self::from_project("", "", application)
    }

    /// The directories of a project; see [`AppLayout::from_project`].
    pub fn from_project(
        qualifier: &str,
        organization: &str,
        application: &str,
    ) -> Result<Self, DirectoriesError> {
        L::from_project(qualifier, organization, application).map(Self::new)
    }
}

impl Directories<Rooted> {
    /// Every directory under `root`; see [`Rooted`].
    pub fn from_path(root: impl Into<PathBuf>) -> Self {
        Self::new(Rooted::new(root))
    }
}

/// A directory [`Directories::ensure`] created or verified. Derefs to its path.
///
/// On Windows it keeps the directory and its ancestors open without delete sharing until it
/// is dropped, so they cannot be renamed or replaced after the check.
#[derive(Debug)]
pub struct EnsuredDir {
    path: PathBuf,
    _guards: Vec<private::Guard>,
}

impl EnsuredDir {
    fn new(path: PathBuf, guards: Vec<private::Guard>) -> Self {
        Self {
            path,
            _guards: guards,
        }
    }

    /// The directory's path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Deref for EnsuredDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}
