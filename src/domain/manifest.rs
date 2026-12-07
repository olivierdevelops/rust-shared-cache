use super::cache_key::BuildKey;
use super::invocation::OutputRole;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain OutputFile { role: OutputRole; relative_name: String; size: u64; mode: u32; digest: String }
// vhco:about One file a compilation produced, named relatively so it can be restored into any project. The digest is the BLAKE3 of its bytes when stored; it is empty on a freshly scanned file and filled in by the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputFile {
    pub role: OutputRole,
    pub relative_name: String,
    pub size: u64,
    pub mode: u32,
    /// Lowercase hex BLAKE3 of the file's bytes at store time; `""` until stored.
    pub digest: String,
}

/// (file name relative to the entry, its BLAKE3 now or `None` when missing or
/// unreadable), as `check_integrity` compares them. A named alias because
/// vhco 1.1.0 cannot parse a tuple type in a use-case signature (PROP-2026-0011 TYPE-01).
pub type ObservedDigests = Vec<(String, Option<String>)>;

// vhco:domain Manifest { schema_version: u32; build_key: BuildKey; crate_name: String; outputs: Vec<OutputFile> }
// vhco:about The record of one cached compilation. Written last when storing, so its presence implies its files exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub build_key: BuildKey,
    pub crate_name: String,
    pub outputs: Vec<OutputFile>,
}

// vhco:domain StorePlan { build_key: BuildKey; files: Vec<OutputFile>; diagnostics: Option<Vec<String>> }
// vhco:about What to write into the cache for one compilation. `diagnostics`: for an own crate, the stderr lines its compile printed (artifact notifications left out), stored with the entry and replayed on a hit (PROP-2026-0012 IO-02); `None` for dependencies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePlan {
    pub build_key: BuildKey,
    pub crate_name: String,
    pub files: Vec<OutputFile>,
    pub source_dir: PathBuf,
    pub diagnostics: Option<Vec<String>>,
}

// vhco:domain Placement { relative_name: String; destination: PathBuf; mode: u32 }
// vhco:about Where one cached file must land in this project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub relative_name: String,
    pub destination: PathBuf,
    pub mode: u32,
}

// vhco:domain RestorePlan { build_key: BuildKey; placements: Vec<Placement>; not_before_ns: Option<i128>; isolate: bool }
// vhco:about Where every file of a cache hit must be written for this invocation, and the oldest mtime the restored files may keep: the newest of the inputs Cargo compares them against (PROP-2026-0013). `None` when no input time is known, and then no mtime is changed. `isolate` is set for an entry that feeds a build script, and for every entry where linked outputs are compiled per target directory (Windows, PLAN-2026-0023 W-1): a file of it that needs a newer mtime becomes this target directory's own copy (PROP-2026-0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestorePlan {
    pub build_key: BuildKey,
    pub placements: Vec<Placement>,
    /// Nanoseconds since the Unix epoch.
    pub not_before_ns: Option<i128>,
    pub isolate: bool,
}

// vhco:domain MarkEdge { digest: String; key: BuildKey; externs: Vec<String> }
// vhco:about One step of the walk below a build script (PROP-2026-0014): an output digest prefix (16 hex), the entry that produced it, and that entry's own dependency digest prefixes from its explain record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkEdge {
    pub digest: String,
    pub key: BuildKey,
    pub externs: Vec<String>,
}
