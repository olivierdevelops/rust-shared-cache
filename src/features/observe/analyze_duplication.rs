use crate::domain::{
    ArtifactKind, ContentFingerprint, ContentHash, DuplicationReport, FileIdentity, HashedArtifact,
    KindBreakdown, PackageDuplication,
};
use std::collections::{BTreeMap, HashMap, HashSet};

// vhco:usecase observe.analyze_duplication(artifacts: Vec<HashedArtifact>, skipped_missing: usize) -> DuplicationReport
// vhco:label Analyze duplication
// vhco:about Pure analysis: how much artifact content is stored more than once. This is experiment E4, whose result gates milestones 3 and 4.
pub fn analyze_duplication(
    artifacts: &[HashedArtifact],
    skipped_missing: usize,
) -> DuplicationReport {
    // vhco:todo count-once-per-inode -- collapse artifacts sharing a (device, inode) to ONE physical file before counting anything; hard links the filesystem already shares must never be counted as separate copies, or the observer inflates its own savings
    let mut seen_identity: HashSet<FileIdentity> = HashSet::new();
    let mut physical: Vec<&HashedArtifact> = Vec::with_capacity(artifacts.len());
    for artifact in artifacts {
        // A zeroed identity means the platform could not report one; treat such files as distinct.
        let unknown_identity = artifact.identity.device == 0 && artifact.identity.inode == 0;
        if unknown_identity || seen_identity.insert(artifact.identity) {
            physical.push(artifact);
        }
    }

    // vhco:step Totals are over physical files only — this is the honest denominator.
    let total_files = physical.len();
    let total_bytes: u64 = physical.iter().map(|a| a.size).sum();

    // vhco:todo group-by-hash -- group physical files by content hash to find identical content stored more than once
    let mut unique: HashMap<&ContentHash, u64> = HashMap::new();
    for artifact in &physical {
        unique.entry(&artifact.hash).or_insert(artifact.size);
    }
    let unique_files = unique.len();
    let unique_bytes: u64 = unique.values().sum();

    // vhco:todo compute-unique -- duplication ratio is (total - unique) / total, guarded against empty input
    let duplication_ratio = if total_bytes == 0 {
        0.0
    } else {
        (total_bytes - unique_bytes) as f64 / total_bytes as f64
    };

    // vhco:todo split-by-kind -- the same totals per artifact kind, because rmeta and rlib deduplicate at very different rates
    let mut kind_total: BTreeMap<ArtifactKind, (u64, usize)> = BTreeMap::new();
    let mut kind_unique: BTreeMap<ArtifactKind, HashMap<&ContentHash, u64>> = BTreeMap::new();
    for artifact in &physical {
        let entry = kind_total
            .entry(artifact.artifact.kind.clone())
            .or_insert((0, 0));
        entry.0 += artifact.size;
        entry.1 += 1;
        kind_unique
            .entry(artifact.artifact.kind.clone())
            .or_default()
            .entry(&artifact.hash)
            .or_insert(artifact.size);
    }
    let by_kind = kind_total
        .into_iter()
        .map(|(kind, (total, count))| {
            let unique_bytes = kind_unique
                .get(&kind)
                .map(|m| m.values().sum::<u64>())
                .unwrap_or(0);
            KindBreakdown {
                kind,
                total_bytes: total,
                unique_bytes,
                file_count: count,
            }
        })
        .collect();

    // vhco:todo rank-waste -- rank packages by wasted bytes descending, so the report names the worst offenders first
    let mut pkg_total: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    let mut pkg_unique: BTreeMap<&str, HashMap<&ContentHash, u64>> = BTreeMap::new();
    for artifact in &physical {
        let name = artifact.artifact.package_name.as_str();
        let entry = pkg_total.entry(name).or_insert((0, 0));
        entry.0 += artifact.size;
        entry.1 += 1;
        pkg_unique
            .entry(name)
            .or_default()
            .entry(&artifact.hash)
            .or_insert(artifact.size);
    }
    let mut by_package: Vec<PackageDuplication> = pkg_total
        .into_iter()
        .map(|(name, (total, copies))| {
            let unique_bytes = pkg_unique
                .get(name)
                .map(|m| m.values().sum::<u64>())
                .unwrap_or(0);
            PackageDuplication {
                package_name: name.to_string(),
                total_bytes: total,
                unique_bytes,
                wasted_bytes: total.saturating_sub(unique_bytes),
                copies,
            }
        })
        .collect();
    by_package.sort_by(|a, b| {
        b.wasted_bytes
            .cmp(&a.wasted_bytes)
            .then_with(|| a.package_name.cmp(&b.package_name))
    });

    // vhco:todo emit-fingerprints -- carry the distinct (hash, size) pairs into the report; the machine-wide summary can only deduplicate across projects if it can see each project's content identities
    let mut contents: Vec<ContentFingerprint> = unique
        .iter()
        .map(|(hash, size)| ContentFingerprint {
            hash: (*hash).clone(),
            size: *size,
        })
        .collect();
    contents.sort_by(|a, b| a.hash.hex.cmp(&b.hash.hex));

    DuplicationReport {
        total_files,
        unique_files,
        total_bytes,
        unique_bytes,
        duplication_ratio,
        by_kind,
        by_package,
        skipped_missing,
        contents,
    }
}
