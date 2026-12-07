//! Linux: FICLONE clones, statvfs access-time flag, `~/.cache`.

use std::path::Path;

pub(super) fn default_cache_dir() -> &'static str {
    ".cache"
}

/// Copy-on-write clone with the `FICLONE` ioctl (btrfs, XFS); false where unsupported (ext4
/// answers EOPNOTSUPP). The destination must not exist; a failed attempt removes it.
pub fn clone_file(source: &Path, destination: &Path) -> bool {
    use std::os::fd::AsRawFd;
    const FICLONE: libc::c_ulong = 0x4004_9409;
    let Ok(input) = std::fs::File::open(source) else {
        return false;
    };
    let Ok(output) = std::fs::File::create(destination) else {
        return false;
    };
    let result = unsafe { libc::ioctl(output.as_raw_fd(), FICLONE, input.as_raw_fd()) };
    if result != 0 {
        let _ = std::fs::remove_file(destination);
        return false;
    }
    true
}

/// Clones are a Linux option, not the preferred placement (PROP-2026-0013 A1 stays deferred).
pub fn prefer_clone() -> bool {
    false
}

/// Whether the filesystem holding `path` updates access times (`statvfs`, `ST_NOATIME`).
pub fn access_times_maintained(path: &Path) -> Option<bool> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) } != 0 {
        return None;
    }
    Some(stats.f_flag & libc::ST_NOATIME == 0)
}

/// Whether the linker reproduces linked outputs byte for byte, so they may be cached.
pub fn linked_outputs_reproducible() -> bool {
    true
}
