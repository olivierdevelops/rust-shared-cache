use super::cache_key::BuildKey;
use serde::{Deserialize, Serialize};

// vhco:domain EntryUsage { build_key: BuildKey; size: u64; reclaimable_bytes: u64; last_used: i64 }
// vhco:about One cache entry as garbage collection sees it: what it occupies, how much of that deleting it would actually return to the disk, and when it was last useful.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryUsage {
    pub build_key: BuildKey,
    /// Allocated bytes (`st_blocks * 512`) of every file in the entry.
    pub size: u64,
    /// The part of `size` held by files with a single hard link: deleting the
    /// entry returns exactly these bytes. A file also linked from a project's
    /// `target/` stays on disk when the cache entry is removed.
    pub reclaimable_bytes: u64,
    pub last_used: i64,
}

// vhco:domain ReachabilitySet { keys: Vec<BuildKey> }
// vhco:about The entries collection must not remove. Derived by tracing what exists now, never by refcounting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReachabilitySet {
    pub keys: Vec<BuildKey>,
}

impl ReachabilitySet {
    pub fn contains(&self, key: &BuildKey) -> bool {
        self.keys.iter().any(|k| k == key)
    }
}

// vhco:domain EvictionPlan { evict: Vec<BuildKey>; freed_bytes: u64; reclaimed_bytes: u64; dry_run: bool }
// vhco:about Exactly which entries to remove and how much that frees. Identical in dry-run mode, but marked so nothing is deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvictionPlan {
    pub evict: Vec<BuildKey>,
    /// Sum of the evicted entries' `size`: what the cache stops holding.
    pub freed_bytes: u64,
    /// Sum of the evicted entries' `reclaimable_bytes`: what the disk regains.
    pub reclaimed_bytes: u64,
    pub dry_run: bool,
}

// vhco:domain GcReport { scanned: usize; evicted: usize; freed_bytes: u64; reclaimed_bytes: u64; dry_run: bool }
// vhco:about What a collection run did, or would have done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcReport {
    pub scanned: usize,
    pub evicted: usize,
    pub freed_bytes: u64,
    pub reclaimed_bytes: u64,
    pub dry_run: bool,
}

// vhco:domain DoctorReport { cache_dir: PathBuf; capabilities: FsCapabilities; strategy: Strategy; entry_count: usize; total_bytes: u64; reclaimable_bytes: u64; policy: PolicyResolution; remap: RemapPlan; warnings: Vec<String>; closures: ScrubReport; version: String; wrapper: WrapperStatus; auto_gc: AutoGcStatus; disabled: bool; platform: String; c_route: CRouteStatus }
// vhco:about The facts that decide whether the cache can work: what the filesystem supports, what was chosen, and what the user should know about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    pub cache_dir: std::path::PathBuf,
    pub capabilities: super::materialization::FsCapabilities,
    pub strategy: super::materialization::Strategy,
    pub entry_count: usize,
    pub total_bytes: u64,
    /// Bytes held only by the cache (single hard link): what `gc` can return.
    pub reclaimable_bytes: u64,
    /// The effective store policy, with any override that was refused.
    pub policy: super::policy::PolicyResolution,
    /// Whether automatic path remapping is active for the working directory's target directory.
    pub remap: super::remap::RemapPlan,
    pub warnings: Vec<String>,
    /// Closure records, and how many still hold environment values (PROP-2026-0008).
    pub closures: super::closure::ScrubReport,
    /// `CARGO_PKG_VERSION` of the running tool (PROP-2026-0009 CMD-04).
    pub version: String,
    /// Whether, and from where, Cargo is configured to run this tool's wrapper.
    pub wrapper: super::setup::WrapperStatus,
    /// Automatic gc state and limits.
    pub auto_gc: super::setup::AutoGcStatus,
    /// `RUST_CACHE_DISABLE` is set: builds bypass the cache.
    pub disabled: bool,
    /// `<os> <arch>` (PROP-2026-0017 CMD-01).
    pub platform: String,
    /// Whether build scripts' C reaches the cache (PROP-2026-0022 CMD-03).
    pub c_route: super::setup::CRouteStatus,
}
