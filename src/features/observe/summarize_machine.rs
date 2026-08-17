use super::ports::ObservationStore;
use crate::domain::MachineSummary;
use std::collections::HashMap;

// vhco:usecase observe.summarize_machine() -> MachineSummary needs ObservationStore
// vhco:label Summarize machine-wide duplication
// vhco:about Aggregates every recorded observation into the single figure experiment E4 gates milestones 3 and 4 on. The whole point is CROSS-project duplication: the same crate compiled identically in five projects must count once.
pub fn summarize_machine(store: &dyn ObservationStore) -> Result<MachineSummary, String> {
    let observations = store.all()?;

    // vhco:todo aggregate-machine -- keep only the newest observation per project so repeated runs never double-count, then sum each project's total bytes
    let mut newest: HashMap<String, &crate::domain::Observation> = HashMap::new();
    for observation in &observations {
        newest
            .entry(observation.project.clone())
            .and_modify(|existing| {
                if observation.observed_at >= existing.observed_at {
                    *existing = observation;
                }
            })
            .or_insert(observation);
    }

    let project_count = newest.len();
    let total_bytes: u64 = newest
        .values()
        .map(|observation| observation.report.total_bytes)
        .sum();

    // vhco:todo dedupe-across-projects -- union every project's content fingerprints and count each distinct hash ONCE; this cross-project figure is experiment E4's headline number and the gate on milestones 3 and 4
    let mut distinct: HashMap<&str, u64> = HashMap::new();
    let mut any_fingerprints = false;
    for observation in newest.values() {
        for fingerprint in &observation.report.contents {
            any_fingerprints = true;
            distinct
                .entry(fingerprint.hash.hex.as_str())
                .or_insert(fingerprint.size);
        }
    }

    // Observations recorded before fingerprints existed carry none; fall back to
    // per-project unique bytes rather than silently reporting an impossible 100% saving.
    let unique_bytes: u64 = if any_fingerprints {
        distinct.values().sum()
    } else {
        newest
            .values()
            .map(|observation| observation.report.unique_bytes)
            .sum()
    };

    let duplication_ratio = if total_bytes == 0 {
        0.0
    } else {
        (total_bytes.saturating_sub(unique_bytes)) as f64 / total_bytes as f64
    };

    Ok(MachineSummary {
        project_count,
        total_bytes,
        unique_bytes,
        potential_saving_bytes: total_bytes.saturating_sub(unique_bytes),
        duplication_ratio,
    })
}
