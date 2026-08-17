use super::cache_key::BuildKey;
use serde::{Deserialize, Serialize};

// vhco:domain EntryUsage { build_key: BuildKey; size: u64; last_used: i64 }
// vhco:about One cache entry as garbage collection sees it: what it costs and when it was last useful.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryUsage {
    pub build_key: BuildKey,
    pub size: u64,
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

// vhco:domain EvictionPlan { evict: Vec<BuildKey>; freed_bytes: u64; dry_run: bool }
// vhco:about Exactly which entries to remove and how much that frees. Identical in dry-run mode, but marked so nothing is deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvictionPlan {
    pub evict: Vec<BuildKey>,
    pub freed_bytes: u64,
    pub dry_run: bool,
}

// vhco:domain GcReport { scanned: usize; evicted: usize; freed_bytes: u64; dry_run: bool }
// vhco:about What a collection run did, or would have done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcReport {
    pub scanned: usize,
    pub evicted: usize,
    pub freed_bytes: u64,
    pub dry_run: bool,
}

// vhco:domain DoctorReport { cache_dir: PathBuf; capabilities: FsCapabilities; strategy: Strategy; entry_count: usize; total_bytes: u64; warnings: Vec<String> }
// vhco:about The facts that decide whether the cache can work: what the filesystem supports, what was chosen, and what the user should know about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    pub cache_dir: std::path::PathBuf,
    pub capabilities: super::materialization::FsCapabilities,
    pub strategy: super::materialization::Strategy,
    pub entry_count: usize,
    pub total_bytes: u64,
    pub warnings: Vec<String>,
}
