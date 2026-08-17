use serde::{Deserialize, Serialize};

// vhco:domain LockRecord { pid: u32; created_unix_ns: i64; hostname: String }
// vhco:about Who holds a per-key lock and since when. v0.3.2 wrote an EMPTY lock file, so a build killed between taking the lock and releasing it left a file nothing could ever judge — and that key became permanently unstorable, silently. Recording the owner is what makes a lock reclaimable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockRecord {
    pub pid: u32,
    pub created_unix_ns: i64,
    /// The machine that took the lock. A cache on a shared mount can hold locks
    /// from several hosts, and a local pid says nothing about a remote one.
    pub hostname: String,
}

// vhco:domain LockDecision { decision: String }
// vhco:about What to do about a lock someone else already holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockDecision {
    /// The owner is gone or the lock has outlived its time-to-live. Take it.
    Reclaim,
    /// The owner is alive and within its time-to-live. Leave it alone.
    Wait,
}

// vhco:domain GcRoot { pid: u32; key: String; created_unix_ns: i64 }
// vhco:about A declaration that a running build is reading a cache entry, so collection must not remove it. Registered for the duration of a restore and swept when its owner exits.
//
// This is deliberately NOT a lock. A lock would make the collector and the
// builder contend; a root is advisory — GC reads it and declines to sweep, and
// the builder never blocks. It is also self-healing: a root whose owner died is
// ignored, so a crash cannot pin an entry permanently the way a refcount would.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcRoot {
    pub pid: u32,
    pub key: String,
    pub created_unix_ns: i64,
}

// vhco:domain CompilerMemo { path: String; mtime_ns: i64; size: u64; binary_hash: String; version: String; host: String }
// vhco:about A remembered compiler identity, so the wrapper does not re-derive it on every invocation.
//
// Measured, not assumed: identifying the compiler costs ~16.8 ms, of which the
// `rustc -vV` process spawn is ~16.8 ms and hashing the 646 KB binary is
// ~0.7 ms. On a 19-crate build that is roughly 300 ms paid on every build,
// including one that is entirely cache hits.
//
// A memo that served a STALE identity would produce a wrong key rather than a
// slow build, so it is bound to the exact binary that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilerMemo {
    pub path: String,
    pub mtime_ns: i64,
    pub size: u64,
    pub binary_hash: String,
    pub version: String,
    pub host: String,
}

impl CompilerMemo {
    /// Whether this memo describes the binary currently on disk.
    ///
    /// `(mtime, size)` is the same identity test `make` and `ccache` rely on: a
    /// `rustup` update rewrites the file and moves its mtime. It is not a
    /// content hash, which is the point — re-hashing on every invocation is the
    /// cost being removed. `--no-compiler-memo` exists for the paranoid case.
    pub fn matches(&self, mtime_ns: i64, size: u64) -> bool {
        self.mtime_ns == mtime_ns && self.size == size
    }
}
