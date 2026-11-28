use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain EnvEntry { name: String; value: Option<String> }
// vhco:about One environment variable a compilation read, as rustc reported it. `value: None` means the variable was READ AND FOUND UNSET — which `option_env!` turns into `None` and is a different compilation from reading it as an empty string.
//
// Measured: the same source built with `MY_SETTING=alpha` and `MY_SETTING=beta`
// produces different `.rmeta` bytes. Up to v0.3.3 both produced the same key,
// because only RUSTFLAGS, CARGO_ENCODED_RUSTFLAGS and RUSTC_BOOTSTRAP were
// digested and a crate's own reads reached the key not at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvEntry {
    pub name: String,
    pub value: Option<String>,
}

// vhco:domain SourceClosure { fast_key: String; paths: Vec<PathBuf>; env: Option<Vec<EnvEntry>>; recorded_at: i64 }
// vhco:about Everything a compilation actually read — source files and environment — as rustc reported it through dep-info. The crate root names only itself; a crate's `mod` declarations and its `env!` reads both pull in inputs that appear nowhere on the command line.
//
// This is a PREDICTION of what to hash, never an authority on correctness. If
// it under-reports a file the compilation READ, the artifact it points at was
// compiled from the fuller set and carries a different full key, so the lookup
// misses. It cannot report a file the compilation would REJECT: adding
// foo/mod.rs beside foo.rs changes no digested input, yet rustc now fails
// (E0761). The module-layout guard (closure.guard_module_layout) covers that
// transition for the two module spellings only; it is not complete negative
// lookup tracking, and unreported proc-macro reads remain outside the key.
//
// `env` is optional because records written by v0.3.2 and v0.3.3 predate it.
// Such a record cannot complete a v4 key, so it is treated as stale rather than
// as "read no environment" — the difference between those two would otherwise
// be a false hit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceClosure {
    /// The key computed from everything EXCEPT what the compilation reads. Two
    /// compilations with the same fast key read the same set often enough that
    /// one recorded closure serves both; when they do not, the shape change
    /// forces a miss and the record is rewritten.
    pub fast_key: String,
    /// In the order rustc reported them. The order is part of the key, so a
    /// re-recorded closure re-keys rather than silently colliding.
    pub paths: Vec<PathBuf>,
    /// The environment rustc reported, or `None` for a record written before
    /// environment was keyed.
    #[serde(default)]
    pub env: Option<Vec<EnvEntry>>,
    pub recorded_at: i64,
}

// vhco:domain ScrubReport { scanned: u64; holding: u64; scrubbed: u64; failed: u64 }
// vhco:about Closure records examined, how many still held environment values, how many were rewritten without them, and how many could not be read or rewritten.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScrubReport {
    pub scanned: u64,
    pub holding: u64,
    pub scrubbed: u64,
    pub failed: u64,
}

// vhco:domain DeleteReport { scanned: usize; deleted: usize; failed: usize }
// vhco:about Closure records examined by gc's age pass, how many were (or in a dry run would be) deleted as unused for longer than the age limit, and how many could not be deleted (PROP-2026-0009 C-05).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeleteReport {
    pub scanned: usize,
    pub deleted: usize,
    pub failed: usize,
}

// vhco:domain ClosureDecision { decision: String }
// vhco:about What to do about a compilation's closure. There is no third option that keys on a subset: a partial digest is how a cache serves code it never compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosureDecision {
    /// No usable closure. Run the compiler, record what it read, and key on
    /// that. Never approximate with the crate root.
    CompileAndRecord,
    /// A complete record whose every source could be digested. These files and
    /// this environment complete the key.
    DigestThese(Vec<PathBuf>, Vec<EnvEntry>),
}
