use serde::{Deserialize, Serialize};

// vhco:domain ExternDigest { name: String; digest: String }
// vhco:about One dependency a compilation linked against: its extern name and the first 16 hex characters of the BLAKE3 digest of the file it read. The same digest prefix appears in the producing entry's manifest, which is how a variant is traced to the dependency variant behind it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExternDigest {
    pub name: String,
    pub digest: String,
}

// vhco:domain EnvDigest { name: String; value_digest: Option<String> }
// vhco:about One environment variable the key folded: its name and 16 hex characters of the BLAKE3 digest of the value as keyed. The value itself is never stored; null means read and found unset.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EnvDigest {
    pub name: String,
    pub value_digest: Option<String>,
}

// vhco:domain Explanation { schema: u32; crate_name: String; package: Option<String>; crate_version: Option<String>; features: Vec<String>; codegen: Vec<String>; edition: Option<String>; target: Option<String>; compiler: String; externs: Vec<ExternDigest>; env: Vec<EnvDigest>; other: Vec<String>; recorded_at: i64 }
// vhco:about The readable ingredients of one entry's key, written beside its manifest at store time (IO-01). Two entries of one crate with different explanations are two variants; the fields that differ say why they were stored twice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    pub schema: u32,
    pub crate_name: String,
    /// The Cargo package (`CARGO_PKG_NAME`), so build scripts — every one named
    /// `build_script_build` — stay apart. Null in records written without it.
    #[serde(default)]
    pub package: Option<String>,
    pub crate_version: Option<String>,
    pub features: Vec<String>,
    pub codegen: Vec<String>,
    pub edition: Option<String>,
    pub target: Option<String>,
    pub compiler: String,
    pub externs: Vec<ExternDigest>,
    pub env: Vec<EnvDigest>,
    pub other: Vec<String>,
    pub recorded_at: i64,
}

impl Explanation {
    /// The only record schema this version reads or writes.
    pub const SCHEMA: u32 = 1;

    /// The explanation with its timestamp cleared: two records that differ only
    /// in when they were written describe the same variant.
    pub fn identity(&self) -> Explanation {
        Explanation {
            recorded_at: 0,
            ..self.clone()
        }
    }
}

// vhco:domain Consumer { target_dir: String; last_used: i64 }
// vhco:about One target directory that produced or restored an entry, and when it last did (IO-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consumer {
    pub target_dir: String,
    pub last_used: i64,
}

// vhco:domain ExplainedEntry { key: String; crate_name: String; allocated_bytes: u64; explanation: Option<Explanation>; consumers: Vec<Consumer>; output_digests: Vec<String>; compile_ms: Option<u64>; own_crate: bool }
// vhco:about One cache entry as why/align/stats see it: its manifest's crate and output digests (16-hex prefixes, sorted), its allocated bytes, its explanation if one was recorded, its consumers, and how long the stored compilation took when that was recorded (PROP-2026-0010 TYPE-02; absent for entries stored before v0.5.0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainedEntry {
    pub key: String,
    pub crate_name: String,
    pub allocated_bytes: u64,
    pub explanation: Option<Explanation>,
    pub consumers: Vec<Consumer>,
    pub output_digests: Vec<String>,
    pub compile_ms: Option<u64>,
    /// The entry holds one of the user's own crates (it has a diagnostics record; PROP-2026-0012).
    #[serde(default)]
    pub own_crate: bool,
}

// vhco:domain ReuseSummary { entries: u64; entry_bytes: u64; reused_entries: u64; reused_bytes: u64; restores: u64; restored_bytes: u64; avoided_ms: u64; timed_reused_entries: u64; own_crate_entries: u64; own_crate_bytes: u64 }
// vhco:about What the cache has served, read from the cache itself (PROP-2026-0010 TYPE-01). Every figure is a lower bound: restores count once per (entry, other target directory), never per rebuild.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReuseSummary {
    pub entries: u64,
    pub entry_bytes: u64,
    pub reused_entries: u64,
    pub reused_bytes: u64,
    pub restores: u64,
    pub restored_bytes: u64,
    pub avoided_ms: u64,
    pub timed_reused_entries: u64,
    /// Entries of the user's own crates (RUST_CACHE_WORKSPACE), included in `entries`.
    pub own_crate_entries: u64,
    pub own_crate_bytes: u64,
}

// vhco:domain Difference { field: String; added: Vec<String>; removed: Vec<String> }
// vhco:about One field in which a variant differs from the reference variant. For list fields `added`/`removed` hold members; for scalar fields they hold the single values; for externs and env they hold names (a name whose digest changed appears in both).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub field: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

// vhco:domain Variant { index: u32; keys: Vec<String>; allocated_bytes: u64; explanation: Explanation; consumers: Vec<Consumer>; last_used: Option<i64>; differs: Vec<Difference> }
// vhco:about One distinct explanation of a crate and the entries that share it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variant {
    pub index: u32,
    pub keys: Vec<String>,
    pub allocated_bytes: u64,
    pub explanation: Explanation,
    pub consumers: Vec<Consumer>,
    pub last_used: Option<i64>,
    pub differs: Vec<Difference>,
}

// vhco:domain Unexplained { entries: u32; allocated_bytes: u64 }
// vhco:about Entries of the crate stored without an explanation record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unexplained {
    pub entries: u32,
    pub allocated_bytes: u64,
}

// vhco:domain VariantReport { crate: String; label: String; package: Option<String>; version: Option<String>; entries: u32; allocated_bytes: u64; variants: Vec<Variant>; unexplained: Unexplained }
// vhco:about One unit of the `why` result (`why --json` prints an array of these): one package at one version, its reference variant first, then the others, each naming how it differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantReport {
    #[serde(rename = "crate")]
    pub crate_name: String,
    /// `<crate>@<version>`, or `<package>/<crate>@<version>` when they differ.
    pub label: String,
    pub package: Option<String>,
    pub version: Option<String>,
    pub entries: u32,
    pub allocated_bytes: u64,
    pub variants: Vec<Variant>,
    pub unexplained: Unexplained,
}

// vhco:domain AlignedCrate { crate: String; variants: u32; reclaimable_bytes: u64; fields: Vec<String>; follows_from: Vec<String> }
// vhco:about One crate stored in several variants: the bytes held by its non-reference variants, the fields they differ in, and the root crates they follow from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignedCrate {
    #[serde(rename = "crate")]
    pub crate_name: String,
    pub variants: u32,
    pub reclaimable_bytes: u64,
    pub fields: Vec<String>,
    pub follows_from: Vec<String>,
}

// vhco:domain Root { crate: String; fields: Vec<String>; differences: Vec<Difference>; dependents: Vec<String>; attributed_bytes: u64 }
// vhco:about One root cause: a crate whose variants differ in something other than their dependencies, the crates whose duplicates follow from it, and the bytes involved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Root {
    #[serde(rename = "crate")]
    pub crate_name: String,
    pub fields: Vec<String>,
    pub differences: Vec<Difference>,
    pub dependents: Vec<String>,
    pub attributed_bytes: u64,
}

// vhco:domain AlignmentReport { roots: Vec<Root>; crates: Vec<AlignedCrate>; total_reclaimable_bytes: u64 }
// vhco:about The `align` result (`align --json`): root causes first, then every multi-variant crate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignmentReport {
    pub roots: Vec<Root>,
    pub crates: Vec<AlignedCrate>,
    pub total_reclaimable_bytes: u64,
}
