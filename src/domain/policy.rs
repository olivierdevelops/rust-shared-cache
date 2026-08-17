use serde::{Deserialize, Serialize};

// vhco:domain CachePolicy { cache_project_crates: bool; cache_dependencies: bool; minimum_compile_time_ms: u64; read_only: bool }
// vhco:about Caching policy. Defaults follow the specification: dependencies cached, workspace-local crates not, and a minimum compile time below which caching costs more than recompiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachePolicy {
    pub cache_project_crates: bool,
    pub cache_dependencies: bool,
    pub minimum_compile_time_ms: u64,
    pub read_only: bool,
}

impl Default for CachePolicy {
    fn default() -> Self {
        // project section 57.
        CachePolicy {
            cache_project_crates: false,
            cache_dependencies: true,
            minimum_compile_time_ms: 250,
            read_only: false,
        }
    }
}

// vhco:domain VerifyVerdict { identical: bool; first_divergence: Option<String> }
// vhco:about The result of recompiling a cache hit and comparing it byte for byte. A divergence is a correctness alarm, never a warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyVerdict {
    pub identical: bool,
    pub first_divergence: Option<String>,
}

// vhco:domain LockToken { key: String; acquired: bool }
// vhco:about Whether this process holds the lock for a build key. An unacquired token means proceed without caching, never block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockToken {
    pub key: String,
    pub acquired: bool,
}
