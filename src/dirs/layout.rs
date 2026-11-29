//! The layouts that decide where each directory lives.

use std::path::{Component, Path, PathBuf};

use etcetera::AppStrategy;
use etcetera::app_strategy::AppStrategyArgs;

use super::DirectoriesError;

/// Where an application's directories live.
///
/// [`Native`], [`Xdg`] and [`Rooted`] cover the common cases; implement it for any other
/// layout. A layout without a state or runtime directory returns `None`, and
/// [`Directories`](super::Directories) falls back to the data or cache directory.
pub trait Layout {
    /// The configuration directory.
    fn config(&self) -> PathBuf;

    /// The persistent data directory.
    fn data(&self) -> PathBuf;

    /// The cache directory.
    fn cache(&self) -> PathBuf;

    /// The state directory, if the layout has one.
    fn state(&self) -> Option<PathBuf> {
        None
    }

    /// The runtime directory, if the layout has one.
    fn runtime(&self) -> Option<PathBuf> {
        None
    }

    /// The temporary directory.
    fn tmp(&self) -> PathBuf {
        std::env::temp_dir()
    }

    /// A directory every private directory lives under, which
    /// [`ensure`](super::Directories::ensure) secures too.
    fn secure_root(&self) -> Option<&Path> {
        None
    }
}

/// A [`Layout`] built from project metadata: a reverse-DNS `qualifier` (such as `com` or
/// `io.github`), an `organization` and an `application` name.
pub trait AppLayout: Layout + Sized {
    /// Builds the layout for a project. The qualifier and organization may be empty.
    fn from_project(
        qualifier: &str,
        organization: &str,
        application: &str,
    ) -> Result<Self, DirectoriesError>;
}

#[cfg(windows)]
type NativeStrategy = etcetera::app_strategy::Windows;

#[cfg(any(target_os = "macos", target_os = "ios"))]
type NativeStrategy = etcetera::app_strategy::Apple;

#[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
type NativeStrategy = etcetera::app_strategy::Xdg;

/// The platform's own convention: Known Folders under `<organization>\<application>` on
/// Windows, `~/Library` folders named by bundle id on Apple platforms, XDG elsewhere.
#[derive(Clone, Debug)]
pub struct Native(NativeStrategy);

/// The XDG base directories on every platform, named by the lowercased application name
/// with spaces replaced by hyphens.
#[derive(Clone, Debug)]
pub struct Xdg(etcetera::app_strategy::Xdg);

/// Every directory at `<root>/<label>`, tmp included, with `root` secured by
/// [`ensure`](super::Directories::ensure).
#[derive(Clone, Debug)]
pub struct Rooted {
    root: PathBuf,
}

impl Rooted {
    /// A layout rooted at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The root every directory lives under.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Layout for Rooted {
    fn config(&self) -> PathBuf {
        self.root.join("config")
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    fn state(&self) -> Option<PathBuf> {
        Some(self.root.join("state"))
    }

    fn runtime(&self) -> Option<PathBuf> {
        Some(self.root.join("runtime"))
    }

    fn tmp(&self) -> PathBuf {
        self.root.join("tmp")
    }

    fn secure_root(&self) -> Option<&Path> {
        Some(&self.root)
    }
}

/// Implements [`Layout`] and [`AppLayout`] for a wrapper around an `etcetera` strategy.
macro_rules! strategy_layout {
    ($layout:ident, $strategy:ty) => {
        impl Layout for $layout {
            fn config(&self) -> PathBuf {
                self.0.config_dir()
            }

            fn data(&self) -> PathBuf {
                self.0.data_dir()
            }

            fn cache(&self) -> PathBuf {
                self.0.cache_dir()
            }

            fn state(&self) -> Option<PathBuf> {
                self.0.state_dir()
            }

            fn runtime(&self) -> Option<PathBuf> {
                self.0.runtime_dir()
            }
        }

        impl AppLayout for $layout {
            fn from_project(
                qualifier: &str,
                organization: &str,
                application: &str,
            ) -> Result<Self, DirectoriesError> {
                let args = project_args(qualifier, organization, application)?;

                <$strategy>::new(args)
                    .map(Self)
                    .map_err(|_| DirectoriesError::NoHome)
            }
        }
    };
}

strategy_layout!(Native, NativeStrategy);
strategy_layout!(Xdg, etcetera::app_strategy::Xdg);

/// Validates the project names and builds the `etcetera` arguments.
fn project_args(
    qualifier: &str,
    organization: &str,
    application: &str,
) -> Result<AppStrategyArgs, DirectoriesError> {
    check_name("qualifier", qualifier, true)?;
    check_name("organization", organization, true)?;
    check_name("application", application, false)?;

    Ok(AppStrategyArgs {
        top_level_domain: qualifier.to_string(),
        author: organization.to_string(),
        app_name: application.to_string(),
    })
}

/// Rejects a name that would not name a directory of its own: anything but one plain path
/// component (so `.`, `..` and, on Windows, a drive prefix such as `C:escape` are rejected),
/// or a name with a `/` or `\` on any platform.
fn check_name(
    field: &'static str,
    value: &str,
    may_be_empty: bool,
) -> Result<(), DirectoriesError> {
    let invalid = if value.is_empty() {
        !may_be_empty
    } else {
        value.contains(['/', '\\']) || !is_one_plain_component(value)
    };

    if invalid {
        return Err(DirectoriesError::InvalidName {
            field,
            value: value.to_string(),
        });
    }

    Ok(())
}

/// Whether `value` parses as exactly one normal path component equal to itself.
fn is_one_plain_component(value: &str) -> bool {
    let mut components = Path::new(value).components();

    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(name)), None) if name == value
    )
}
