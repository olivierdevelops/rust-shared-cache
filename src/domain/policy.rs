use serde::{Deserialize, Serialize};

// vhco:domain CachePolicy { cache_project_crates: bool; cache_dependencies: bool; minimum_compile_time_ms: u64; read_only: bool; cache_linked_outputs: bool }
// vhco:about Caching policy. Dependencies are cached and workspace-local crates are not. The minimum compile time defaults to 0 (store every successful dependency compile): since a stored miss is a hard link, storing a fast crate costs a hash and a link, and refusing it cost disk and hits (RPT-2026-0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachePolicy {
    pub cache_project_crates: bool,
    pub cache_dependencies: bool,
    pub minimum_compile_time_ms: u64,
    pub read_only: bool,
    /// Linked outputs (`proc-macro`, `dylib`, `cdylib`, `bin`) may be cached. False where the
    /// platform's linker does not reproduce them byte for byte (macOS: the debug map records
    /// object-file paths and times; TEST-2026-0019 F-2).
    pub cache_linked_outputs: bool,
}

impl Default for CachePolicy {
    fn default() -> Self {
        // project section 57.
        CachePolicy {
            cache_project_crates: false,
            cache_dependencies: true,
            minimum_compile_time_ms: CachePolicy::DEFAULT_MINIMUM_COMPILE_MS,
            read_only: false,
            cache_linked_outputs: true,
        }
    }
}

impl CachePolicy {
    /// Before v0.3.6 this was 250. Raising it back is `RUST_CACHE_MIN_COMPILE_MS=250`.
    pub const DEFAULT_MINIMUM_COMPILE_MS: u64 = 0;
    /// The largest accepted override: ten minutes, far beyond any crate.
    pub const MAX_MINIMUM_COMPILE_MS: u64 = 600_000;
}

// vhco:domain PolicyOverrides { read_only: bool; min_compile_ms: Option<String>; linked_outputs_reproducible: bool; workspace: bool }
// vhco:about The raw policy inputs read from the environment at the edge, before any validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyOverrides {
    pub read_only: bool,
    pub min_compile_ms: Option<String>,
    /// The platform's linker reproduces linked outputs byte for byte (false on macOS).
    pub linked_outputs_reproducible: bool,
    /// `RUST_CACHE_WORKSPACE` is set to a non-empty value other than `0`: own crates are cached
    /// too, when compiled without `-C incremental` (PROP-2026-0012).
    pub workspace: bool,
}

impl Default for PolicyOverrides {
    fn default() -> Self {
        PolicyOverrides {
            read_only: false,
            min_compile_ms: None,
            linked_outputs_reproducible: true,
            workspace: false,
        }
    }
}

// vhco:domain PolicySource { source: String }
// vhco:about Where the effective store threshold came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicySource {
    Default,
    Environment,
}

// vhco:domain RejectedOverride { name: String; value: String; reason: String }
// vhco:about An override that could not be used, kept so it is reported rather than silently ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedOverride {
    pub name: String,
    pub value: String,
    pub reason: String,
}

impl RejectedOverride {
    /// The one line shown for it, on stderr under verbose and as a doctor warning.
    pub fn message(&self) -> String {
        format!("ignoring {}=\"{}\": {}", self.name, self.value, self.reason)
    }
}

// vhco:domain PolicyResolution { policy: CachePolicy; threshold_source: PolicySource; rejected: Vec<RejectedOverride> }
// vhco:about The effective policy plus what was asked for and refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyResolution {
    pub policy: CachePolicy,
    pub threshold_source: PolicySource,
    pub rejected: Vec<RejectedOverride>,
}

// vhco:domain VerifyVerdict { identical: bool; first_divergence: Option<String> }
// vhco:about The result of recompiling a cache hit and comparing it byte for byte. A divergence is a correctness alarm, never a warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyVerdict {
    pub identical: bool,
    pub first_divergence: Option<String>,
}

// vhco:domain IntegrityVerdict { intact: bool; first_mismatch: Option<String> }
// vhco:about Whether every file of a cache entry still matches the digest recorded when it was stored. A mismatch means the entry must not be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityVerdict {
    pub intact: bool,
    pub first_mismatch: Option<String>,
}

// vhco:domain LockToken { key: String; acquired: bool }
// vhco:about Whether this process holds the lock for a build key. An unacquired token means proceed without caching, never block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockToken {
    pub key: String,
    pub acquired: bool,
}
