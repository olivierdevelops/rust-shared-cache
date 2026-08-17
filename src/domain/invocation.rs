use super::artifact::ContentHash;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain FlagArity { takes_value: bool }
// vhco:about Whether a known rustc flag consumes the following argument. Getting this wrong would mis-split the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagArity {
    pub takes_value: bool,
}

// vhco:domain FlagSpec { name: String; arity: FlagArity }
// vhco:about One entry in the known-flag registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagSpec {
    pub name: String,
    pub arity: FlagArity,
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

// vhco:domain ParsedInvocation { is_probe: bool; crate_name: String; crate_types: Vec<String>; emit: Vec<String>; extra_filename: String; metadata: String; out_dir: PathBuf; sources: Vec<PathBuf>; externs: Vec<PathBuf>; has_incremental: bool; unknown_flags: Vec<String>; target: Option<String> }
// vhco:about A rustc command line broken into the parts that matter for caching. Everything not understood is recorded in unknown_flags rather than discarded.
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
    pub externs: Vec<PathBuf>,
    pub has_incremental: bool,
    pub unknown_flags: Vec<String>,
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
