//! Application directories with a layout chosen by type.
//!
//! [`Directories<L>`](Directories) resolves an application's config, data, cache, state,
//! runtime and tmp directories once, through a [`Layout`] picked statically:
//!
//! - [`Native`]: the platform's convention (Known Folders on Windows, `~/Library` on Apple
//!   platforms, XDG elsewhere).
//! - [`Xdg`]: the XDG base directories on every platform.
//! - [`Rooted`]: every directory under one root, for tests, containers and portable installs.
//!
//! ```no_run
//! use aquifer::dirs::{DirKind, Directories, Xdg};
//!
//! let dirs = Directories::<Xdg>::for_app("myapp")?;
//! let runtime = dirs.ensure(DirKind::Runtime)?;
//! println!("socket at {}", runtime.join("app.sock").display());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! A [`ConfigManagerBuilder::directories`](crate::ConfigManagerBuilder::directories) load (or
//! [`ConfigManager::with_directories`](crate::ConfigManager::with_directories) on a manager)
//! lets config values say `${@config}`, `${@runtime}`, ..., and
//! [`config_dir`](Directories::config_dir) is where to look for the files:
//!
//! ```no_run
//! use aquifer::dirs::{Directories, Xdg};
//! use aquifer::{ConfigManager, Files};
//!
//! let dirs = Directories::<Xdg>::for_app("myapp")?;
//! let manager = ConfigManager::builder()
//!     .directories(&dirs)
//!     .plan(Files::new(dirs.config_dir(), "application"))
//!     .load()?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod config;
mod directories;
mod error;
mod kind;
mod layout;
mod private;

pub use directories::{Directories, EnsuredDir};
pub use error::DirectoriesError;
pub use kind::DirKind;
pub use layout::{AppLayout, Layout, Native, Rooted, Xdg};

#[cfg(test)]
mod tests;
