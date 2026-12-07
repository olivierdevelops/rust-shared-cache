//! Trimming Cargo target directories (PROP-2026-0016).
use serde::{Deserialize, Serialize};

// vhco:domain UnitRecord { package: String; kinds: Vec<String>; hash: String; last_use: i64; paths: Vec<String>; bytes: u64 }
// vhco:about One Cargo unit in a profile directory, found by its fingerprint directory: `.fingerprint/<package>-<hash>` (Cargo up to 1.99) or `build/<crate>/<hash>/fingerprint` (Cargo 1.100, where the unit is that whole `build/<crate>/<hash>/` directory). `kinds` are the fingerprint's kind files (`lib-x`, `test-bin-x`, …; not cached-message `output-*` files); `last_use` is the latest access or modification time of its fingerprint files, in Unix seconds; `paths` are every file and directory of the unit, the fingerprint directory first; `bytes` are the allocated bytes of its single-link files.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitRecord {
    pub package: String,
    pub kinds: Vec<String>,
    pub hash: String,
    pub last_use: i64,
    pub paths: Vec<String>,
    pub bytes: u64,
}

// vhco:domain AgedEntry { group: String; path: String; newest: i64; bytes: u64 }
// vhco:about An incremental directory (grouped by crate name) or a target/tmp entry (its own group), with the newest modification time under it and its single-link bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgedEntry {
    pub group: String,
    pub path: String,
    pub newest: i64,
    pub bytes: u64,
}

// vhco:domain ProfileSnapshot { dir: String; locked: bool; units: Vec<UnitRecord>; incremental: Vec<AgedEntry> }
// vhco:about One profile directory (one holding `.fingerprint/` or Cargo 1.100's `build/<crate>/<hash>/fingerprint/`). `locked` means Cargo holds its build lock; then nothing in it is listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSnapshot {
    pub dir: String,
    pub locked: bool,
    pub units: Vec<UnitRecord>,
    pub incremental: Vec<AgedEntry>,
}

// vhco:domain TargetSnapshot { target_dir: String; profiles: Vec<ProfileSnapshot>; tmp: Vec<AgedEntry>; tmp_locked: bool }
// vhco:about A target directory as trim sees it. `tmp_locked` means some profile's build lock was busy, so target/tmp is left alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSnapshot {
    pub target_dir: String,
    pub profiles: Vec<ProfileSnapshot>,
    pub tmp: Vec<AgedEntry>,
    pub tmp_locked: bool,
}

// vhco:domain TrimAction { kind: String; path: String; bytes: u64 }
// vhco:about One path to remove. variants of kind: unit, incremental, tmp. A unit contributes one action per path; its bytes are carried by its fingerprint-directory action and the others carry 0, so the sum is the unit's bytes once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimAction {
    pub kind: String,
    pub path: String,
    pub bytes: u64,
}

// vhco:domain TrimPlan { target_dir: String; actions: Vec<TrimAction>; skipped: Vec<String>; freed_bytes: u64 }
// vhco:about What trim removes from one target directory, sorted by path, and the profile directories (and target/tmp) it skipped because a build was running.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimPlan {
    pub target_dir: String,
    pub actions: Vec<TrimAction>,
    pub skipped: Vec<String>,
    pub freed_bytes: u64,
}

// vhco:domain TargetCandidate { path: String; valid: bool }
// vhco:about A requested or recorded path, resolved to its target directory when it is one (or holds a `target/` that is), with whether it validates as a Cargo target directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetCandidate {
    pub path: String,
    pub valid: bool,
}

// vhco:domain TrimSelection { targets: Vec<String>; forget: Vec<String>; invalid: Vec<String> }
// vhco:about The target directories to trim, the registry records to forget, and requested paths that are not target directories (any of those refuses the command).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimSelection {
    pub targets: Vec<String>,
    pub forget: Vec<String>,
    pub invalid: Vec<String>,
}

// vhco:domain TrimFailure { path: String; error: String }
// vhco:about A path trim could not remove, with the operating system's reason (PROP-2026-0018 R6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimFailure {
    pub path: String,
    pub error: String,
}

// vhco:domain TrimTargetReport { target_dir: String; units: u32; incremental: u32; tmp: u32; freed_bytes: u64; skipped: Vec<String>; failed: Vec<String>; failures: Vec<TrimFailure> }
// vhco:about The result for one target directory: units, incremental directories and tmp entries removed (or that would be), bytes freed on disk, skipped profiles and paths that could not be removed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimTargetReport {
    pub target_dir: String,
    pub units: u32,
    pub incremental: u32,
    pub tmp: u32,
    pub freed_bytes: u64,
    pub skipped: Vec<String>,
    /// The paths of `failures`, kept for JSON consumers of v0.6.0.
    pub failed: Vec<String>,
    pub failures: Vec<TrimFailure>,
}

// vhco:domain TrimReport { dry_run: bool; older_than_days: u32; targets: Vec<TrimTargetReport>; freed_bytes: u64; forgotten: u32 }
// vhco:about The whole run, as `trim --json` prints it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimReport {
    pub dry_run: bool,
    pub older_than_days: u32,
    pub targets: Vec<TrimTargetReport>,
    pub freed_bytes: u64,
    pub forgotten: u32,
}
