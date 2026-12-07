//! Windows (PROP-2026-0017 phase B): Win32 calls through `windows-sys`; std where it suffices.
//! Compiled and linted on Linux for `x86_64-pc-windows-msvc`; behaviour verified only on a Windows
//! runner (PLAN-2026-0023 gate).

use super::FileFacts;
use std::fs::{Metadata, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn default_cache_dir() -> &'static str {
    // Not used: `cache_base` below reads %LOCALAPPDATA% instead of a directory under HOME.
    "AppData/Local"
}

/// The cache base: `XDG_CACHE_HOME`, else `%LOCALAPPDATA%` (PROP-2026-0017 R10).
pub fn windows_cache_base() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The user's profile directory (`%USERPROFILE%`).
pub fn windows_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Whether process `pid` is running: it can be opened and has not exited.
pub fn is_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            // Access denied still means the process exists.
            return std::io::Error::last_os_error().raw_os_error() == Some(5);
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE as u32
    }
}

/// The computer name (`COMPUTERNAME`), or `unknown`.
pub fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Facts through a handle on `path`, opened without following a reparse point (as `lstat`):
/// volume serial, file index, link count, allocation size. Times come from `metadata`.
pub fn file_facts(path: &Path, metadata: &Metadata) -> FileFacts {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileStandardInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_STANDARD_INFO,
    };
    let seconds = |time: std::io::Result<std::time::SystemTime>| {
        time.ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    };
    let mut facts = FileFacts {
        links: 1,
        allocated: metadata.len(),
        accessed_s: seconds(metadata.accessed()),
        modified_s: seconds(metadata.modified()),
        mode: mode_of(metadata),
        ..FileFacts::default()
    };
    let Ok(file) = OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    else {
        return facts;
    };
    let handle = file.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
    unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(handle, &mut info) != 0 {
            facts.device = info.dwVolumeSerialNumber as u64;
            facts.file_id = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            facts.links = info.nNumberOfLinks as u64;
        }
        let mut standard: FILE_STANDARD_INFO = std::mem::zeroed();
        if GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            &mut standard as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
        ) != 0
        {
            facts.allocated = standard.AllocationSize.max(0) as u64;
        }
    }
    facts
}

/// Windows has no mode bits: read-only files report 0o444, others 0o644.
pub fn mode_of(metadata: &Metadata) -> u32 {
    if metadata.permissions().readonly() {
        0o444
    } else {
        0o644
    }
}

/// Set a file's (or directory's) modification time. Windows needs a handle opened for
/// `FILE_WRITE_ATTRIBUTES` (a read-only `File::open` is refused with "Access is denied", found by the
/// first Windows CI run); the right is granted on files with the read-only attribute too.
pub fn set_modified(path: &Path, time: std::time::SystemTime) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
    };
    OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?
        .set_times(std::fs::FileTimes::new().set_modified(time))
}

/// Files under the user's profile are private by the profile's default ACL; nothing to add.
pub fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    options
}

/// No mode on Windows; the file gets the directory's default ACL.
pub fn with_mode(options: &mut OpenOptions, _mode: u32) -> &mut OpenOptions {
    options
}

/// Only the read-only bit maps: a mode without owner write (0o200) makes the file read-only.
pub fn set_mode(path: &Path, mode: u32) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    let mut permissions = metadata.permissions();
    permissions.set_readonly(mode & 0o200 == 0);
    std::fs::set_permissions(path, permissions).is_ok()
}

/// Windows runs any file by path; a regular file counts.
pub fn is_executable(metadata: &Metadata) -> bool {
    metadata.is_file()
}

/// The child gets no console and its own process group, so a Ctrl-C to the build does not reach it.
pub fn detach(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
}

/// ReFS block cloning is deferred (PROP-2026-0017 A5): never cloned.
pub fn clone_file(_source: &Path, _destination: &Path) -> bool {
    false
}

pub fn prefer_clone() -> bool {
    false
}

/// NTFS last-access updates follow the system setting `NtfsDisableLastAccessUpdate`
/// (`fsutil behavior query disablelastaccess`): bit 0 set means disabled, whether user-set (1) or
/// system-managed (3, as on GitHub's runners, E-06). Unreadable: unknown.
pub fn access_times_maintained(_path: &Path) -> Option<bool> {
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD,
    };
    let key: Vec<u16> = "SYSTEM\\CurrentControlSet\\Control\\FileSystem\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "NtfsDisableLastAccessUpdate\0".encode_utf16().collect();
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both names are NUL-terminated UTF-16; `value` and `size` describe a writable DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(value & 1 == 0)
}

/// MSVC's linker writes a time stamp into the PE header and a fresh GUID into the PDB reference, so a
/// build script, proc-macro or binary differs between two links (the second Windows CI run,
/// 2026-12-07: `CACHE DIVERGENCE` for build scripts under `RUST_CACHE_VERIFY=1`): never cached.
pub fn linked_outputs_reproducible() -> bool {
    false
}
