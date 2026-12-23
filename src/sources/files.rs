//! Files on disk as a loading primitive: a search by base name, one named file beside a base,
//! or one exact file.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use super::origin::Presence;
use super::pattern::{FilePattern, InvalidName};
use super::plan::{Flow, Plan, Requests, Round};
use super::source::{File, Pick, Writable};
use crate::format::{ConfigFormats, Format, extensions};
use crate::managed::{ConfigError, ConfigErrorKind};

/// Config files found by name, or one exact file, as a one-round plan.
///
/// A search reads every `<dir>/<base>.<ext>` that exists, one per extension of its format set,
/// in search order; each is optional, so a missing directory loads nothing. An exact file is
/// required.
///
/// `N` says which set that is. By default ([`Inherit`]) it is the run's: the manager's set, so
/// `ConfigManager<Toml>` searches `.toml` alone. [`formats::<T>()`](Self::formats) narrows a
/// search to the set `T` as a type, `Files<T>`, whatever set the manager reads with.
pub struct Files<N = Inherit> {
    kind: Kind,
    pick: Pick,
    writable: Writable,
    narrowing: PhantomData<fn() -> N>,
}

#[derive(Clone, Debug)]
enum Kind {
    /// Every `<dir>/<base>.<ext>`, in the set's extension order, each optional.
    Search {
        dir: PathBuf,
        base: Cow<'static, str>,
    },
    /// One file.
    Exact { path: PathBuf, presence: Presence },
}

/// The format set a [`Files`] searches with, given the run's set `S`.
///
/// Implemented by [`Inherit`], which is `S` itself, and by every [`ConfigFormats`], which is that
/// set whatever `S` is. Sealed.
pub trait Narrowing: sealed::Sealed + 'static {
    /// The set to search with in a run that reads with `S`.
    type Set<S: ConfigFormats>: ConfigFormats;
}

/// The run's own format set: what an unnarrowed [`Files`] searches with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Inherit;

impl Narrowing for Inherit {
    type Set<S: ConfigFormats> = S;
}

impl<T: ConfigFormats> Narrowing for T {
    type Set<S: ConfigFormats> = T;
}

mod sealed {
    use super::Inherit;
    use crate::format::ConfigFormats;

    /// Keeps [`Narrowing`](super::Narrowing) to `Inherit` and the format sets.
    pub trait Sealed {}

    impl Sealed for Inherit {}

    impl<T: ConfigFormats> Sealed for T {}
}

impl Files {
    /// Every `<dir>/<base>.<ext>` the run's set claims, each optional.
    pub fn new(dir: impl Into<PathBuf>, base: impl Into<Cow<'static, str>>) -> Self {
        Self::of(Kind::Search {
            dir: dir.into(),
            base: base.into(),
        })
    }

    /// The files `pattern` names for `name` beside `base` in `dir`, searched like
    /// [`new`](Self::new). A `/` in the pattern's stem is a subdirectory of `dir`.
    pub fn named(
        dir: impl Into<PathBuf>,
        base: impl Into<Cow<'static, str>>,
        pattern: &FilePattern,
        name: &str,
    ) -> Result<Self, InvalidName> {
        Ok(Self::of(named_beside(
            dir.into(),
            &base.into(),
            pattern,
            name,
        )?))
    }

    /// Exactly `path`, required. The format of the run's set that claims its extension parses
    /// it, unless [`format`](Self::format) names one; an extension no format claims fails the
    /// load with [`ConfigErrorKind::UnsupportedFormat`].
    pub fn exact(path: impl Into<PathBuf>) -> Self {
        Self::of(Kind::Exact {
            path: path.into(),
            presence: Presence::Required,
        })
    }

    fn of(kind: Kind) -> Self {
        Self {
            kind,
            pick: Pick::Extension,
            writable: Writable::default(),
            narrowing: PhantomData,
        }
    }
}

impl<N: Narrowing> Files<N> {
    /// Searches with the set `T` instead of the run's, such as `.formats::<(Toml, Json5)>()`.
    pub fn formats<T: ConfigFormats>(self) -> Files<T> {
        Files {
            kind: self.kind,
            pick: Pick::Extension,
            writable: self.writable,
            narrowing: PhantomData,
        }
    }

    /// Parses with `format` alone. An exact file is parsed with it whatever its extension; a
    /// search tries only its extensions.
    pub fn format<F: Format + ConfigFormats>(self, _format: F) -> Files<F> {
        Files {
            kind: self.kind,
            pick: Pick::First,
            writable: self.writable,
            narrowing: PhantomData,
        }
    }

    /// These files, as ones the application may write settings back to: every file a search
    /// tries is [`File::writable`], present or not. With no file present yet, the first one
    /// in search order, `<base>.<first extension of the set>`, is the default write target.
    ///
    /// Under a `ProfilePlan` (feature `profiles`), a writable root makes only the root
    /// writable, or the root an environment selects, never a profile's files or an include.
    #[cfg(feature = "write")]
    #[must_use]
    pub fn writable(self) -> Self {
        Self {
            writable: Writable(true),
            ..self
        }
    }

    /// These files with the write mark of `other`.
    #[cfg(feature = "profiles")]
    pub(crate) fn marked_as(self, other: &Self) -> Self {
        Self {
            writable: other.writable,
            ..self
        }
    }

    /// The directory and base name a pattern resolves against: a search's own, or an exact
    /// file's parent and stem (empty when the stem is not UTF-8).
    pub fn base(&self) -> (&Path, &str) {
        match &self.kind {
            Kind::Search { dir, base } => (dir, base),
            Kind::Exact { path, .. } => (
                path.parent().unwrap_or(Path::new("")),
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(""),
            ),
        }
    }

    /// The optional files of profile `name` beside this base, searched with this base's set.
    /// An exact base narrows them to one file with its own extension, parsed as it is. They are
    /// never writable, whatever this base is.
    #[cfg(feature = "profiles")]
    pub(crate) fn profile(&self, pattern: &FilePattern, name: &str) -> Result<Self, InvalidName> {
        let (dir, base) = self.base();

        let Kind::Exact { path, .. } = &self.kind else {
            return Ok(self.with(named_beside(dir.to_path_buf(), base, pattern, name)?));
        };

        let mut file = dir.join(pattern.stem(base, name)?).into_os_string();

        if let Some(extension) = path.extension() {
            file.push(".");
            file.push(extension);
        }

        Ok(self.with(Kind::Exact {
            path: file.into(),
            presence: Presence::Optional,
        }))
    }

    /// Requests these files into `requests`, each layered as it is read, for a run that reads
    /// with `S`.
    pub(crate) fn request<S: ConfigFormats>(
        &self,
        requests: &mut Requests,
    ) -> Result<(), ConfigError> {
        for file in self.files::<S>()? {
            requests.push(file);
        }

        Ok(())
    }

    /// The sources of these files for a run that reads with `S`, in search order: a search
    /// tries every extension of its set.
    pub(crate) fn files<S: ConfigFormats>(&self) -> Result<Vec<File<N::Set<S>>>, ConfigError> {
        match &self.kind {
            Kind::Search { dir, base } => extensions::<N::Set<S>>()
                .into_iter()
                .map(|extension| {
                    let path = dir.join(format!("{base}.{extension}"));

                    Ok(self.file::<S>(path)?.optional())
                })
                .collect(),

            Kind::Exact { path, presence } => {
                if path.file_stem().and_then(|stem| stem.to_str()).is_none() {
                    return Err(ConfigErrorKind::UnsupportedFormat { path: path.clone() }.into());
                }

                let file = self.file::<S>(path.clone())?;

                Ok(vec![match presence {
                    Presence::Required => file,
                    Presence::Optional => file.optional(),
                }])
            }
        }
    }

    /// The file at `path`, parsed the way this search picks.
    fn file<S: ConfigFormats>(&self, path: PathBuf) -> Result<File<N::Set<S>>, ConfigError> {
        let file = match self.pick {
            Pick::Extension => File::by_extension(path)?,
            Pick::First => File::first(path),
        };

        Ok(file.marked(self.writable))
    }

    /// `kind` with this search's set and pick, unmarked.
    #[cfg(feature = "profiles")]
    fn with(&self, kind: Kind) -> Self {
        Self {
            kind,
            pick: self.pick,
            writable: Writable::default(),
            narrowing: PhantomData,
        }
    }
}

impl<N> Clone for Files<N> {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind.clone(),
            pick: self.pick,
            writable: self.writable,
            narrowing: PhantomData,
        }
    }
}

impl<N> fmt::Debug for Files<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = f.debug_struct("Files");

        debug
            .field("kind", &self.kind)
            .field("pick", &self.pick)
            .field("formats", &std::any::type_name::<N>());
        #[cfg(feature = "write")]
        debug.field("writable", &self.writable.0);

        debug.finish()
    }
}

impl<S: ConfigFormats, N: Narrowing> Plan<S> for Files<N> {
    fn round(
        &mut self,
        _round: &Round<'_, S>,
        requests: &mut Requests,
    ) -> Result<Flow, ConfigError> {
        self.request::<S>(requests)?;

        Ok(Flow::Done)
    }
}

/// The search `pattern` names for `name` beside `base` in `dir`.
fn named_beside(
    dir: PathBuf,
    base: &str,
    pattern: &FilePattern,
    name: &str,
) -> Result<Kind, InvalidName> {
    let stem = pattern.stem(base, name)?;
    let file = stem
        .file_name()
        .and_then(|file| file.to_str())
        .expect("a pattern stem ends in a UTF-8 file name")
        .to_owned();
    let dir = match stem.parent() {
        Some(parent) => dir.join(parent),
        None => dir,
    };

    Ok(Kind::Search {
        dir,
        base: Cow::Owned(file),
    })
}

#[cfg(test)]
mod tests;
