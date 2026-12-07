//! macOS: clonefile on APFS, statfs access-time flag, `~/Library/Caches`.

use std::path::Path;

pub(super) fn default_cache_dir() -> &'static str {
    "Library/Caches"
}

/// Copy-on-write clone with `clonefile(2)` (APFS); false elsewhere (HFS+, network volumes).
/// The destination must not exist.
pub fn clone_file(source: &Path, destination: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let (Ok(src), Ok(dst)) = (
        std::ffi::CString::new(source.as_os_str().as_bytes()),
        std::ffi::CString::new(destination.as_os_str().as_bytes()),
    ) else {
        return false;
    };
    unsafe { libc::clonefile(src.as_ptr(), dst.as_ptr(), 0) == 0 }
}

/// On APFS a clone costs no blocks and gives each checkout its own file, so file times never
/// travel between checkouts as they do through a shared hard link (INC-2026-0007): preferred.
pub fn prefer_clone() -> bool {
    true
}

/// Whether the volume holding `path` updates access times (`statfs`, `MNT_NOATIME`).
pub fn access_times_maintained(path: &Path) -> Option<bool> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c_path.as_ptr(), &mut stats) } != 0 {
        return None;
    }
    Some(stats.f_flags & (libc::MNT_NOATIME as u32) == 0)
}

/// ld64's debug map (N_OSO stabs) records each object file's path and modification time, so a
/// proc-macro or binary differs between two compiles (TEST-2026-0019 F-2): never cached.
pub fn linked_outputs_reproducible() -> bool {
    false
}
