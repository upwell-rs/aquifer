//! Safe wrappers over the libc calls the unix checks need: the only unsafe code on unix.

#![allow(unsafe_code)]

/// The calling process's effective user id.
pub(super) fn effective_uid() -> u32 {
    // SAFETY: `geteuid` takes no arguments, touches no memory and cannot fail.
    unsafe { libc::geteuid() }
}
