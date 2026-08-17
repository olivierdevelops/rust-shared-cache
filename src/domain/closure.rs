use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain SourceClosure { fast_key: String; paths: Vec<PathBuf>; recorded_at: i64 }
// vhco:about Every source file a compilation actually read, as rustc reported it through dep-info. The crate root names only itself; a crate's `mod` declarations pull in files that appear nowhere on the command line, and v0.3.1 therefore keyed on the root alone — so editing a module served an artifact built from the old one.
//
// This is a PREDICTION of what to hash, never an authority on correctness. If
// it under-reports, the artifact it points at was compiled from the fuller set
// and carries a different full key, so the manifest lookup misses. A stale
// closure can only cause a false MISS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceClosure {
    /// The key computed from everything EXCEPT the closure. Two compilations
    /// with the same fast key read the same set of files often enough that one
    /// recorded closure serves both; when they do not, the shape change forces
    /// a miss and the record is rewritten.
    pub fast_key: String,
    /// In the order rustc reported them. The order is part of the key, so a
    /// re-recorded closure re-keys rather than silently colliding.
    pub paths: Vec<PathBuf>,
    pub recorded_at: i64,
}

// vhco:domain ClosureDecision { decision: String }
// vhco:about What to do about a compilation's source closure. There is no third option that keys on a subset: a partial digest is how a cache serves code it never compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosureDecision {
    /// No usable closure. Run the compiler, record what it read, and key on
    /// that. Never approximate with the crate root.
    CompileAndRecord,
    /// A recorded closure whose every member could be digested. These are the
    /// files whose contents complete the key.
    DigestThese(Vec<PathBuf>),
}
