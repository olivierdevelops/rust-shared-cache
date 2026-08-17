use super::artifact::{ArtifactKind, ContentHash};
use serde::{Deserialize, Serialize};

// vhco:domain KindBreakdown { kind: ArtifactKind; total_bytes: u64; unique_bytes: u64; file_count: usize }
// vhco:about Duplication for one artifact kind. Reported separately because rmeta is expected to deduplicate far better than rlib.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindBreakdown {
    pub kind: ArtifactKind,
    pub total_bytes: u64,
    pub unique_bytes: u64,
    pub file_count: usize,
}

// vhco:domain PackageDuplication { package_name: String; total_bytes: u64; unique_bytes: u64; wasted_bytes: u64; copies: usize }
// vhco:about How much one package wastes. Ranked descending so the report names the worst offenders first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageDuplication {
    pub package_name: String,
    pub total_bytes: u64,
    pub unique_bytes: u64,
    pub wasted_bytes: u64,
    pub copies: usize,
}

// vhco:domain ContentFingerprint { hash: ContentHash; size: u64 }
// vhco:about One distinct piece of content a project holds. Carried in the report so duplication can be measured ACROSS projects, not just within one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentFingerprint {
    pub hash: ContentHash,
    pub size: u64,
}

// vhco:domain DuplicationReport { total_files: usize; unique_files: usize; total_bytes: u64; unique_bytes: u64; duplication_ratio: f64; by_kind: Vec<KindBreakdown>; by_package: Vec<PackageDuplication>; skipped_missing: usize; contents: Vec<ContentFingerprint> }
// vhco:about The result of experiment E4. Its duplication_ratio is the gate on whether milestones 3 and 4 get built at all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DuplicationReport {
    pub total_files: usize,
    pub unique_files: usize,
    pub total_bytes: u64,
    pub unique_bytes: u64,
    pub duplication_ratio: f64,
    pub by_kind: Vec<KindBreakdown>,
    pub by_package: Vec<PackageDuplication>,
    pub skipped_missing: usize,
    /// The distinct content this project holds. Enables cross-project deduplication.
    #[serde(default)]
    pub contents: Vec<ContentFingerprint>,
}

impl DuplicationReport {
    pub fn wasted_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.unique_bytes)
    }
}

// vhco:domain MachineSummary { project_count: usize; total_bytes: u64; unique_bytes: u64; potential_saving_bytes: u64; duplication_ratio: f64 }
// vhco:about Duplication aggregated across every project observed on this machine — the headline number experiment E4 reports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MachineSummary {
    pub project_count: usize,
    pub total_bytes: u64,
    pub unique_bytes: u64,
    pub potential_saving_bytes: u64,
    pub duplication_ratio: f64,
}
