use crate::domain::{ExplainedEntry, ReuseSummary};

// vhco:usecase explain.summarize_reuse(entries: Vec<ExplainedEntry>) -> ReuseSummary
// vhco:label Summarize what the cache has served
// vhco:about Aggregates the consumer records that already sit beside every entry into what the cache has served other target directories: how many entries were reused, how many restores, how many bytes and how much compile time (PROP-2026-0010 API-01). Pure: no I/O, no clock.
pub fn summarize_reuse(entries: &[ExplainedEntry]) -> ReuseSummary {
    let mut summary = ReuseSummary::default();
    for entry in entries {
        // vhco:todo other-target-dirs -- each entry counts c = consumers - 1 restores (never below 0): the target directory that stored it is itself a consumer, so only other target directories are restores
        let restores = (entry.consumers.len() as u64).saturating_sub(1);

        // vhco:todo bytes-by-allocation -- entry_bytes, reused_bytes and restored_bytes use allocated_bytes, the figure why/align already report; restored_bytes is allocated_bytes * c
        // vhco:todo saturate -- every sum saturates instead of overflowing
        summary.entries = summary.entries.saturating_add(1);
        summary.entry_bytes = summary.entry_bytes.saturating_add(entry.allocated_bytes);
        // vhco:todo count-own-crates -- entries of the user's own crates are counted apart as well, so the share own-crate caching takes is visible (PROP-2026-0012 C-06)
        if entry.own_crate {
            summary.own_crate_entries = summary.own_crate_entries.saturating_add(1);
            summary.own_crate_bytes = summary
                .own_crate_bytes
                .saturating_add(entry.allocated_bytes);
        }
        if restores == 0 {
            continue;
        }
        // vhco:todo lower-bound-only -- consumer records are one per target directory per entry and capped, so restores, restored_bytes and avoided_ms are lower bounds, never per-rebuild counts
        summary.reused_entries = summary.reused_entries.saturating_add(1);
        summary.reused_bytes = summary.reused_bytes.saturating_add(entry.allocated_bytes);
        summary.restores = summary.restores.saturating_add(restores);
        summary.restored_bytes = summary
            .restored_bytes
            .saturating_add(entry.allocated_bytes.saturating_mul(restores));

        // vhco:todo time-only-when-known -- avoided_ms sums compile_ms * c over entries that have compile_ms; timed_reused_entries counts the reused entries that do, so the report can say how many are known
        if let Some(compile_ms) = entry.compile_ms {
            summary.timed_reused_entries = summary.timed_reused_entries.saturating_add(1);
            summary.avoided_ms = summary
                .avoided_ms
                .saturating_add(compile_ms.saturating_mul(restores));
        }
    }
    summary
}
