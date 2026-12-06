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

/// A copy-on-write clone through the platform (Linux `FICLONE`, macOS `clonefile`).
fn reflink_impl(source: &Path, destination: &Path) -> bool {
    super::platform::clone_file(source, destination)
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
            // PROP-2026-0017 C-03: where the clone is the platform's native copy-on-write
            // (macOS APFS), it is preferred over a hard link.
            clonefile: reflink && super::platform::prefer_clone(),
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

fn device_of(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .map(|metadata| super::platform::file_facts(path, &metadata).device)
}
