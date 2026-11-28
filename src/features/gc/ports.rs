use crate::domain::{BuildKey, EntryUsage};

// vhco:port EntryEnumerator { entries() -> Vec<EntryUsage>; remove(BuildKey) -> bool }
// vhco:about Reads what the cache currently holds and removes entries an eviction plan names.
pub trait EntryEnumerator {
    fn entries(&self) -> Vec<EntryUsage>;
    fn remove(&self, key: &BuildKey) -> bool;
}

// vhco:port AutoGcState { last_run() -> Option<i64>; mark_started(i64) -> bool; try_lock(i64) -> bool; unlock(); write_log(String) -> bool }
// vhco:about The automatic gc's small on-disk state under `<cache>/gc/`: when it last started (IO-04), the one-at-a-time lock (IO-03) and the last run's report (IO-06). Every failure is reported as `false` or `None` and never fails a build (PROP-2026-0009 C-04).
pub trait AutoGcState {
    fn last_run(&self) -> Option<i64>;
    fn mark_started(&self, now: i64) -> bool;
    /// Take the lock; a lock older than an hour is stale and is taken over once.
    fn try_lock(&self, now: i64) -> bool;
    fn unlock(&self);
    fn write_log(&self, text: &str) -> bool;
}
