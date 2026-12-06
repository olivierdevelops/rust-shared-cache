//! Every operating-system call the infra adapters make, in one place (PROP-2026-0017 C-01).
//!
//! The rest of `infra` calls these functions and never `std::os::unix`, `libc` or `/proc`
//! directly, so a platform is supported by filling in its module here. A function a platform
//! cannot answer returns its documented fallback, and callers keep their existing fallbacks
//! (copy instead of link, "unknown" instead of a fact).

// vhco:infra platform -- the operating-system calls of every adapter, one implementation per platform
// vhco:file process liveness, hostname, file identity and link counts, private files, permissions, detached processes, copy-on-write clones, cache and home directories, access-time support
// vhco:about Linux and macOS share the Unix module; Linux adds FICLONE and statvfs, macOS adds clonefile, statfs and ~/Library/Caches. Windows (PROP-2026-0017 phase B) gets its own module. Nothing here decides anything: it reports facts and performs single calls.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
mod other_unix;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
pub use other_unix::*;

use std::path::PathBuf;

/// What the adapters need to know about a file, from its metadata (PROP-2026-0017 TYPE-01).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileFacts {
    /// Filesystem identity; equal for two paths on the same volume.
    pub device: u64,
    /// File identity within the device; equal for two hard links of one file.
    pub file_id: u64,
    /// Hard links to the file.
    pub links: u64,
    /// Bytes allocated on disk.
    pub allocated: u64,
    /// Last access, Unix seconds.
    pub accessed_s: i64,
    /// Last modification, Unix seconds.
    pub modified_s: i64,
    /// Permission bits (Unix mode & 0o7777).
    pub mode: u32,
}

/// The directory the cache lives in when `XDG_CACHE_HOME` is not set: `~/.cache` on Linux,
/// `~/Library/Caches` on macOS (PROP-2026-0017 R10). `XDG_CACHE_HOME` wins on every platform.
pub fn cache_base() -> PathBuf {
    let xdg = std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    #[cfg(windows)]
    let xdg = xdg.or_else(windows_cache_base);
    xdg.or_else(|| home().map(|home| home.join(default_cache_dir())))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The user's home directory: `HOME`, on Windows `%USERPROFILE%`.
pub fn home() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    #[cfg(windows)]
    let home = windows_home().or(home);
    home
}

/// A binary's file name on this platform (`.exe` on Windows; PROP-2026-0017 C-10).
pub fn executable_name(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
}

/// `<os> <arch>` for `doctor`, e.g. `linux x86_64`, `macos aarch64`.
pub fn description() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}
