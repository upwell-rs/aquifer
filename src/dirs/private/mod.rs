//! Creating directories accessible to the current user only.

#[cfg(not(any(unix, windows)))]
mod other;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(not(any(unix, windows)))]
pub(crate) use other::{Guard, ensure_private_directory};
#[cfg(unix)]
pub(crate) use unix::{Guard, ensure_private_directory};
#[cfg(all(windows, test))]
pub(crate) use windows::apply_world_access_for_test;
#[cfg(windows)]
pub(crate) use windows::{Guard, ensure_private_directory};

#[cfg(test)]
mod tests;
