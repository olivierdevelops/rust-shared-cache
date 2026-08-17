use super::artifact::ContentHash;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain FlagArity { takes_value: bool }
// vhco:about Whether a known rustc flag consumes the following argument. Getting this wrong would mis-split the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagArity {
    pub takes_value: bool,
}

// vhco:domain FlagOrdering { ordering: String }
// vhco:about Whether repeating a flag in a different order changes what rustc produces. Sorting the whole command line — as v0.3.0 did — is correct for `--cfg` and wrong for `-C link-arg`, where the linker consumes arguments in sequence. Classifying each flag is what lets equivalent orderings share a key while genuinely different ones do not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FlagOrdering {
    /// Order-independent: the same occurrences in any order compile identically
    /// (`--cfg`, `--check-cfg`). Safe to sort, and sorting earns extra hits.
    Set,
    /// Order-significant: the relative order of occurrences changes the output
    /// (`-C link-arg`, `--remap-path-prefix`, `-L`, lint flags). Never sorted.
    Sequence,
    /// Only the final occurrence has effect (`--edition`, `-C opt-level`).
    LastWins,
    /// Recognised by the parser but not yet classified. We cannot prove
    /// reordering is safe, so the invocation refuses the cache rather than
    /// guessing — a miss costs time, a wrong guess costs correctness.
    Unclassified,
}

// vhco:domain FlagSpec { name: String; arity: FlagArity; ordering: FlagOrdering }
// vhco:about One entry in the known-flag registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagSpec {
    pub name: String,
    pub arity: FlagArity,
    pub ordering: FlagOrdering,
}

// vhco:domain OutputRole { role: String }
// vhco:about What an output file is for. Restoring by role rather than by absolute path is what lets one cache entry serve any project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OutputRole {
    Rlib,
    Rmeta,
    DyLib,
    Binary,
    DepInfo,
    Other,
}

impl OutputRole {
    pub fn from_name(name: &str) -> Self {
        if name.ends_with(".rlib") {
            OutputRole::Rlib
        } else if name.ends_with(".rmeta") {
            OutputRole::Rmeta
        } else if name.ends_with(".so") || name.ends_with(".dylib") || name.ends_with(".dll") {
            OutputRole::DyLib
        } else if name.ends_with(".d") {
            OutputRole::DepInfo
        } else if !name.contains('.') {
            OutputRole::Binary
        } else {
            OutputRole::Other
        }
    }
}

// vhco:domain Extern { name: String; path: PathBuf }
// vhco:about One `--extern name=path` dependency. The NAME is retained deliberately: v0.3.0 kept only the path and sorted the resulting digests by hash, so two invocations whose extern names were swapped between the same two files produced one key. The name is part of how the crate is referred to in source, so it is part of the compilation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Extern {
    pub name: String,
    pub path: PathBuf,
}

// vhco:domain LibPath { kind: String; path: PathBuf }
// vhco:about One `-L [kind=]path` native library search directory. v0.3.0 dropped these from the key entirely and never digested them, so changing a `.a` under a `-L` directory was invisible to the cache.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LibPath {
    pub kind: String,
    pub path: PathBuf,
}

// vhco:domain ParsedInvocation { is_probe: bool; crate_name: String; crate_types: Vec<String>; emit: Vec<String>; extra_filename: String; metadata: String; out_dir: PathBuf; sources: Vec<PathBuf>; externs: Vec<Extern>; lib_paths: Vec<LibPath>; sysroot: Option<PathBuf>; has_incremental: bool; unknown_flags: Vec<String>; unordered_flags: Vec<String>; target: Option<String> }
// vhco:about A rustc command line broken into the parts that matter for caching. Everything not understood is recorded rather than discarded: an unrecognised flag in unknown_flags, and a recognised-but-unclassified one in unordered_flags. Both refuse the cache.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedInvocation {
    pub is_probe: bool,
    pub crate_name: String,
    pub crate_types: Vec<String>,
    pub emit: Vec<String>,
    pub extra_filename: String,
    pub metadata: String,
    pub out_dir: PathBuf,
    pub sources: Vec<PathBuf>,
    pub externs: Vec<Extern>,
    pub lib_paths: Vec<LibPath>,
    pub sysroot: Option<PathBuf>,
    pub has_incremental: bool,
    pub unknown_flags: Vec<String>,
    /// Recognised flags whose ordering class is `Unclassified`. Kept separate
    /// from `unknown_flags` so `stats` can distinguish "rustc grew a flag" from
    /// "we know this flag but have not proven its ordering is safe".
    pub unordered_flags: Vec<String>,
    pub target: Option<String>,
}

// vhco:domain InputDigest { role: String; hash: ContentHash }
// vhco:about One hashed input contributing to a build key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDigest {
    pub role: String,
    pub hash: ContentHash,
}

// vhco:domain NormalizedInvocation { tokens: Vec<String>; inputs: Vec<InputDigest> }
// vhco:about A canonical, path-free view of an invocation plus the digests of everything it reads. This is what gets hashed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedInvocation {
    pub tokens: Vec<String>,
    pub inputs: Vec<InputDigest>,
}
