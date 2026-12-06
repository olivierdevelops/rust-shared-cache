use crate::domain::FsCapabilities;
use crate::features::materialize::{FsLinker, FsProbe};
use std::path::Path;

// vhco:infra FsMaterializer -- places cached files by hard link, reflink or copy
// vhco:file create hard links, reflinks and copies in the project target directory
// vhco:about Every operation reports success rather than erroring, because the caller's contract is to degrade down the chain rather than fail a build.
pub struct FsMaterializer;

impl FsMaterializer {
    /// Remove any existing destination first: `link(2)` and `FICLONE` both refuse
    /// to overwrite, and a stale artifact left in place would be served instead
    /// of the cached one.
    fn clear(destination: &Path) {
        if destination.exists() {
            let _ = std::fs::remove_file(destination);
        }
        if let Some(parent) = destination.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
}

impl FsLinker for FsMaterializer {
    fn hardlink(&self, source: &Path, destination: &Path) -> bool {
        Self::clear(destination);
        std::fs::hard_link(source, destination).is_ok()
    }

    fn reflink(&self, source: &Path, destination: &Path) -> bool {
        Self::clear(destination);
        reflink_impl(source, destination)
    }

    fn copy(&self, source: &Path, destination: &Path) -> bool {
        Self::clear(destination);
        std::fs::copy(source, destination).is_ok()
    }
}

#[cfg(target_os = "linux")]
fn reflink_impl(source: &Path, destination: &Path) -> bool {
    use std::os::fd::AsRawFd;

    // FICLONE asks the filesystem to share the source's extents copy-on-write.
    // btrfs and XFS support it; ext4 returns EOPNOTSUPP, which is why the
    // caller must always be able to fall back.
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

#[cfg(not(target_os = "linux"))]
fn reflink_impl(_source: &Path, _destination: &Path) -> bool {
    // macOS clonefile and Windows block cloning are not wired up yet; the copy
    // fallback keeps materialization correct everywhere in the meantime.
    false
}

// vhco:infra FsCapabilityProbe -- discovers what the filesystem can do
// vhco:file probe device identity and reflink support between the cache and a project
// vhco:about Capabilities are measured by attempting the operation, not inferred from the filesystem name: a mount option or a network filesystem can withdraw a feature the type nominally has.
pub struct FsCapabilityProbe;

impl FsProbe for FsCapabilityProbe {
    fn capabilities(&self, cache: &Path, target: &Path) -> FsCapabilities {
        let _ = std::fs::create_dir_all(cache);
        let _ = std::fs::create_dir_all(target);

        let same_device = device_of(cache)
            .zip(device_of(target))
            .map(|(a, b)| a == b)
            .unwrap_or(false);

        // Probe by doing: write a scratch file in the cache and try each
        // operation into the target.
        //
        // invariant unique-probe-names (PROP-2026-0011) -- Cargo runs one wrapper process per crate, in parallel, all probing the same cache and target. The scratch files used to have fixed names, so one process deleted or replaced another's mid-probe and a filesystem that supports hard links intermittently reported that it does not; the wrapper then silently copied. Names carry the process id and a per-call counter so no two probes can touch the same file
        let unique = probe_suffix();
        let probe_source = cache.join(format!(".probe-source-{unique}"));
        if std::fs::write(&probe_source, b"probe").is_err() {
            return FsCapabilities::none();
        }
        let linker = FsMaterializer;
        let hardlink_target = target.join(format!(".probe-hardlink-{unique}"));
        let reflink_target = target.join(format!(".probe-reflink-{unique}"));

        let hardlink = linker.hardlink(&probe_source, &hardlink_target);
        let reflink = linker.reflink(&probe_source, &reflink_target);

        let _ = std::fs::remove_file(&probe_source);
        let _ = std::fs::remove_file(&hardlink_target);
        let _ = std::fs::remove_file(&reflink_target);

        FsCapabilities {
            same_device,
            hardlink,
            reflink,
        }
    }
}

/// `<pid>-<n>`: unique across concurrent processes and across calls in one process.
fn probe_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CALLS: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(unix)]
fn device_of(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.dev())
}

#[cfg(not(unix))]
fn device_of(_path: &Path) -> Option<u64> {
    None
}

/// Whether the filesystem holding `path` updates access times, which trim uses to tell a
/// unit still in use (PROP-2026-0018 C-05). `None` when it cannot be told.
#[cfg(target_os = "linux")]
pub fn access_times_maintained(path: &Path) -> Option<bool> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) } != 0 {
        return None;
    }
    Some(stats.f_flag & libc::ST_NOATIME == 0)
}

/// Not determined outside Linux yet (PROP-2026-0017 covers macOS and Windows).
#[cfg(not(target_os = "linux"))]
pub fn access_times_maintained(_path: &Path) -> Option<bool> {
    None
}
