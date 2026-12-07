//! Unix (Linux and macOS): POSIX calls through std's Unix extensions and libc.

use super::FileFacts;
use std::fs::{Metadata, OpenOptions};
use std::path::Path;
use std::process::Command;

/// Whether process `pid` exists. `kill(pid, 0)` sends nothing and only checks: a live process of
/// another user answers EPERM, which still counts as alive. Replaces the `/proc` listing, which
/// macOS does not have (PROP-2026-0017 C-04).
pub fn is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// The machine's host name (`gethostname`), or `unknown`.
pub fn hostname() -> String {
    let mut buffer = [0u8; 256];
    let result =
        unsafe { libc::gethostname(buffer.as_mut_ptr() as *mut libc::c_char, buffer.len()) };
    if result != 0 {
        return "unknown".to_string();
    }
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    let name = String::from_utf8_lossy(&buffer[..end]).trim().to_string();
    if name.is_empty() {
        "unknown".to_string()
    } else {
        name
    }
}

/// Facts from metadata (`stat`, or `lstat` when `metadata` came from `symlink_metadata`):
/// device, inode, links, `st_blocks * 512`, times, mode. The path is not needed on Unix.
pub fn file_facts(_path: &Path, metadata: &Metadata) -> FileFacts {
    use std::os::unix::fs::MetadataExt;
    FileFacts {
        device: metadata.dev(),
        file_id: metadata.ino(),
        links: metadata.nlink(),
        allocated: metadata.blocks().saturating_mul(512),
        accessed_s: metadata.atime(),
        modified_s: metadata.mtime(),
        mode: metadata.mode() & 0o7777,
    }
}

/// Permission bits (`mode & 0o7777`).
pub fn mode_of(metadata: &Metadata) -> u32 {
    use std::os::unix::fs::MetadataExt;
    metadata.mode() & 0o7777
}

/// Set a file's modification time. A read-only handle suffices for the owner, also on a read-only
/// (0444) cache object.
pub fn set_modified(path: &Path, time: std::time::SystemTime) -> std::io::Result<()> {
    std::fs::File::open(path)?.set_times(std::fs::FileTimes::new().set_modified(time))
}

/// Files the cache writes for itself are readable by the owner only (mode 0600).
pub fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(0o600)
}

/// Creates with `mode` (filtered by the umask; follow with `set_mode` to set it exactly).
pub fn with_mode(options: &mut OpenOptions, mode: u32) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(mode)
}

/// Sets permission bits exactly; errors are ignored (a restored file keeps the default mode).
pub fn set_mode(path: &Path, mode: u32) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).is_ok()
}

/// A regular file with an execute bit.
pub fn is_executable(metadata: &Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

/// The child runs in its own process group, so a Ctrl-C to the build does not reach it.
pub fn detach(command: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    command.process_group(0)
}

/// A closed stdout ends the process by SIGPIPE, as for `ls | head`, instead of a panic in
/// `print!` (Rust ignores SIGPIPE by default). Called by `cargo-shared-cache` only.
pub fn restore_sigpipe() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}
