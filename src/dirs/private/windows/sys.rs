//! Safe wrappers over the Win32 security and file APIs the Windows checks need: the only
//! unsafe code on Windows.
//!
//! Raw pointers and handles never leave this module. Callers get owned values that free
//! themselves on drop: [`OwnedHandle`] for handles, [`SecurityDescriptor`] (over a private
//! `LocalAlloc` guard) for descriptors, and owned `String`s for every string Windows returns.

#![allow(unsafe_code)]

use std::ffi::{OsStr, c_void};
use std::io;
use std::mem::{MaybeUninit, size_of};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetTokenInformation, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
#[cfg(test)]
use windows_sys::Win32::Security::{PROTECTED_DACL_SECURITY_INFORMATION, SetFileSecurityW};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_ID_INFO, FILE_SHARE_READ, FILE_SHARE_WRITE, FileAttributeTagInfo, FileIdInfo,
    GetFileInformationByHandleEx, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::core::PWSTR;

/// The parts of a descriptor the checks compare: its owner and its DACL.
const OWNER_AND_DACL: u32 = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;

/// A `LocalAlloc` allocation returned by Windows, freed with `LocalFree` on drop.
struct LocalAllocation(*mut c_void);

impl LocalAllocation {
    /// Takes ownership of `pointer`; `None` when Windows returned null.
    ///
    /// # Safety
    ///
    /// A non-null `pointer` must be a `LocalAlloc` allocation that the caller owns and that
    /// nothing else frees.
    unsafe fn new(pointer: *mut c_void) -> Option<Self> {
        (!pointer.is_null()).then_some(Self(pointer))
    }
}

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: `new` only wraps non-null `LocalAlloc` allocations owned by this value, and
        // this is the only place they are freed.
        unsafe { LocalFree(self.0) };
    }
}

/// A self-relative security descriptor owned by this process.
pub(super) struct SecurityDescriptor(LocalAllocation);

impl SecurityDescriptor {
    /// Parses an SDDL string into a descriptor.
    pub(super) fn from_sddl(sddl: &str) -> io::Result<Self> {
        let encoded: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();

        // SAFETY: `encoded` is NUL-terminated and outlives the call, and `descriptor` is
        // writable storage for the out-pointer.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                encoded.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };

        if converted == 0 {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: on success the API returns a `LocalAlloc` descriptor the caller must free.
        unsafe { Self::own(descriptor) }
    }

    /// The owner and DACL of the file or directory at `path`.
    pub(super) fn owner_and_dacl_of(path: &Path) -> io::Result<Self> {
        let encoded = wide_null(path.as_os_str())?;
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();

        // SAFETY: `encoded` is NUL-terminated and outlives the call. Only the self-contained
        // descriptor is requested (the owner and DACL out-pointers are null, so no interior
        // pointer escapes), and `descriptor` is writable storage for it.
        let status = unsafe {
            GetNamedSecurityInfoW(
                encoded.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_AND_DACL,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            )
        };

        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }

        // SAFETY: on success the API returns a `LocalAlloc` descriptor the caller must free.
        unsafe { Self::own(descriptor) }
    }

    /// The owner and DACL as an SDDL string, for comparing two descriptors.
    pub(super) fn owner_and_dacl_sddl(&self) -> io::Result<String> {
        let mut encoded: PWSTR = ptr::null_mut();
        let mut length = 0u32;

        // SAFETY: `self.raw()` is a live descriptor owned by `self`, and both out-pointers are
        // writable storage.
        let converted = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                self.raw(),
                SDDL_REVISION_1,
                OWNER_AND_DACL,
                &mut encoded,
                &mut length,
            )
        };

        if converted == 0 {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: on success `encoded` is a `LocalAlloc` string the caller must free.
        let Some(_allocation) = (unsafe { LocalAllocation::new(encoded.cast()) }) else {
            return Err(invalid_data("Windows returned an empty SDDL string"));
        };

        if length == 0 {
            return Err(invalid_data("Windows returned an empty SDDL string"));
        }

        // SAFETY: on success `encoded` points to `length` initialized UTF-16 units, the
        // trailing NUL included, which `_allocation` keeps alive until this function returns.
        let units = unsafe { std::slice::from_raw_parts(encoded, length as usize) };
        let units = units.strip_suffix(&[0]).unwrap_or(units);

        String::from_utf16(units).map_err(|_| invalid_data("Windows returned invalid SDDL"))
    }

    /// Replaces the DACL of `path` with this descriptor's, protected from inheritance.
    #[cfg(test)]
    pub(super) fn apply_protected_dacl(&self, path: &Path) -> io::Result<()> {
        let encoded = wide_null(path.as_os_str())?;

        // SAFETY: `encoded` is NUL-terminated and `self.raw()` is a live descriptor; both
        // outlive the call.
        let applied = unsafe {
            SetFileSecurityW(
                encoded.as_ptr(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                self.raw(),
            )
        };

        if applied == 0 {
            return Err(io::Error::last_os_error());
        }

        Ok(())
    }

    /// Wraps a descriptor Windows returned.
    ///
    /// # Safety
    ///
    /// A non-null `descriptor` must be a `LocalAlloc` allocation that the caller owns.
    unsafe fn own(descriptor: PSECURITY_DESCRIPTOR) -> io::Result<Self> {
        // SAFETY: forwarded from this function's contract.
        unsafe { LocalAllocation::new(descriptor) }
            .map(Self)
            .ok_or_else(|| invalid_data("Windows returned an empty security descriptor"))
    }

    fn raw(&self) -> PSECURITY_DESCRIPTOR {
        self.0.0
    }
}

/// One path component opened without following reparse points and without delete sharing.
///
/// While [`handle`](Self::handle) is open the component cannot be renamed or deleted, but an
/// empty directory can still be turned into a reparse point (a junction) by anyone allowed to
/// write to it; the walk re-verifies the chain with [`identity`] and [`is_reparse_point`]
/// once every component is held and therefore non-empty.
pub(super) struct OpenedComponent {
    /// The open handle that pins the component in place.
    pub(super) handle: OwnedHandle,
    attributes: u32,
}

impl OpenedComponent {
    /// Whether the component itself is a reparse point (a symlink or junction).
    pub(super) fn is_reparse_point(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    /// Whether the component is a directory.
    pub(super) fn is_directory(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }
}

/// Opens the existing component at `path` itself, never a reparse-point target.
pub(super) fn open_component(path: &Path) -> io::Result<OpenedComponent> {
    let encoded = wide_null(path.as_os_str())?;

    // SAFETY: `encoded` is NUL-terminated and outlives the call; the security-attributes
    // and template pointers may be null.
    let raw = unsafe {
        CreateFileW(
            encoded.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };

    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `raw` is a valid handle `CreateFileW` just returned, owned by nothing else.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    let attributes = attribute_tag(&handle)?.FileAttributes;

    Ok(OpenedComponent { handle, attributes })
}

/// The identity of an open file: its volume serial number and 128-bit file id.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct FileIdentity {
    volume: u64,
    file: [u8; 16],
}

/// The identity of the file `handle` refers to.
pub(super) fn identity(handle: &OwnedHandle) -> io::Result<FileIdentity> {
    let mut info = FILE_ID_INFO::default();

    // SAFETY: `handle` is open, and `info` is writable storage of exactly the size passed.
    let queried = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileIdInfo,
            ptr::addr_of_mut!(info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };

    if queried == 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(FileIdentity {
        volume: info.VolumeSerialNumber,
        file: info.FileId.Identifier,
    })
}

/// Whether the file `handle` refers to is a reparse point now.
pub(super) fn is_reparse_point(handle: &OwnedHandle) -> io::Result<bool> {
    Ok(attribute_tag(handle)?.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

fn attribute_tag(handle: &OwnedHandle) -> io::Result<FILE_ATTRIBUTE_TAG_INFO> {
    let mut info = FILE_ATTRIBUTE_TAG_INFO::default();

    // SAFETY: `handle` is open, and `info` is writable storage of exactly the size passed.
    let queried = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileAttributeTagInfo,
            ptr::addr_of_mut!(info).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };

    if queried == 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(info)
}

/// Creates the directory at `path` with `descriptor` installed atomically, so it is never
/// visible with inherited permissions. An existing directory is not an error.
pub(super) fn create_directory(path: &Path, descriptor: &SecurityDescriptor) -> io::Result<()> {
    let encoded = wide_null(path.as_os_str())?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.raw(),
        bInheritHandle: 0,
    };

    // SAFETY: `encoded` is NUL-terminated, and `attributes` points to a descriptor that
    // `descriptor` keeps alive; both outlive the call.
    if unsafe { CreateDirectoryW(encoded.as_ptr(), &attributes) } != 0 {
        return Ok(());
    }

    let error = io::Error::last_os_error();

    if error.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) {
        return Ok(());
    }

    Err(error)
}

/// The current process user's SID, as a string such as `S-1-5-21-...`.
pub(super) fn current_user_sid() -> io::Result<String> {
    let mut raw: HANDLE = ptr::null_mut();

    // SAFETY: the current-process pseudo handle is always valid, and `raw` is writable
    // storage for the token handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: on success `raw` is an open token handle this process owns.
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };
    let buffer = token_user(&token)?;

    // SAFETY: `token_user` returns a buffer whose pointer-aligned prefix a successful
    // `TokenUser` query initialized as a `TOKEN_USER`.
    let user = unsafe { buffer.as_ptr().cast::<TOKEN_USER>().read() };
    let mut encoded: PWSTR = ptr::null_mut();

    // SAFETY: `user.User.Sid` points into `buffer`, which stays alive across the call, and
    // `encoded` is writable storage for the out-pointer.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut encoded) } == 0 {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: on success `encoded` is a `LocalAlloc` string the caller must free.
    let Some(_allocation) = (unsafe { LocalAllocation::new(encoded.cast()) }) else {
        return Err(invalid_data("Windows returned an empty SID string"));
    };

    // SAFETY: a successful `ConvertSidToStringSidW` returns a NUL-terminated string, which
    // `_allocation` keeps alive until this function returns.
    let units = unsafe { nul_terminated(encoded) };

    String::from_utf16(units).map_err(|_| invalid_data("Windows returned an invalid SID"))
}

/// Queries `token`'s `TokenUser` information into a pointer-aligned buffer.
fn token_user(token: &OwnedHandle) -> io::Result<Vec<MaybeUninit<usize>>> {
    let mut required = 0u32;

    // SAFETY: a null buffer of length zero is the documented size query, and `required` is
    // writable storage; the call is expected to fail with ERROR_INSUFFICIENT_BUFFER.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            ptr::null_mut(),
            0,
            &mut required,
        );
    }

    if required == 0 {
        return Err(io::Error::last_os_error());
    }

    if (required as usize) < size_of::<TOKEN_USER>() {
        return Err(invalid_data(
            "Windows returned an undersized token-user buffer length",
        ));
    }

    // TOKEN_USER has pointer-aligned fields, so allocate machine words rather than bytes.
    let words = (required as usize).div_ceil(size_of::<usize>());
    let mut buffer = vec![MaybeUninit::<usize>::uninit(); words];

    // SAFETY: `buffer` is pointer-aligned with at least `required` writable bytes, and
    // `required` is writable storage.
    let queried = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            required,
            &mut required,
        )
    };

    if queried == 0 {
        return Err(io::Error::last_os_error());
    }

    Ok(buffer)
}

/// The UTF-16 units before the NUL terminator at `value`.
///
/// # Safety
///
/// `value` must point to a NUL-terminated UTF-16 string that stays alive and unchanged for
/// `'a`.
unsafe fn nul_terminated<'a>(value: *const u16) -> &'a [u16] {
    let mut length = 0;

    // SAFETY: the string is NUL-terminated (the caller's contract), so the scan stops at the
    // terminator without leaving the allocation.
    while unsafe { *value.add(length) } != 0 {
        length += 1;
    }

    // SAFETY: the `length` units before the terminator are initialized and live for `'a`.
    unsafe { std::slice::from_raw_parts(value, length) }
}

/// `value` as a NUL-terminated UTF-16 path. An embedded NUL is rejected: Win32 would treat
/// it as the end of the path and silently act on a truncated one.
fn wide_null(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut encoded: Vec<u16> = value.encode_wide().collect();

    if encoded.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains an embedded NUL",
        ));
    }

    encoded.push(0);

    Ok(encoded)
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
