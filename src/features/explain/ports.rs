use crate::domain::{BuildKey, ExplainedEntry, Explanation};
use std::path::Path;

// vhco:port ExplainStore { save_explanation(BuildKey, Explanation) -> bool; touch_consumer(BuildKey, PathBuf, i64) -> bool; record_cost(BuildKey, u64) -> bool; load_all() -> Vec<ExplainedEntry> }
// vhco:about The explanation and consumer records beside each cache entry (IO-01, IO-02), and the view of every entry why/align read. Bookkeeping only: a failed write never fails a build, and an unreadable record makes an entry unexplained, never misread.
pub trait ExplainStore {
    /// Write IO-01 for an entry atomically. `false` when it was not written.
    fn save_explanation(&self, key: &BuildKey, record: &Explanation) -> bool;
    /// Record that `target_dir` used the entry at `now`, at most once per hour
    /// per (entry, target dir). `false` when nothing was written.
    fn touch_consumer(&self, key: &BuildKey, target_dir: &Path, now: i64) -> bool;
    /// Write `<entry>/cost.json` with how long the stored compilation took
    /// (PROP-2026-0010 API-02, IO-01). `false` when it was not written.
    fn record_cost(&self, key: &BuildKey, compile_ms: u64) -> bool;
    /// Every current-schema entry with its records.
    fn load_all(&self) -> Vec<ExplainedEntry>;
}
