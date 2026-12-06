use crate::domain::{TargetSnapshot, TrimFailure, TrimPlan};

// vhco:port TargetDirScanner { snapshot(String) -> TargetSnapshot; remove(TrimPlan) -> Vec<TrimFailure>; release(String) }
// vhco:about Reads one target directory while holding the build lock of every profile it can lock, removes a plan's paths, and releases the locks. A profile whose lock is busy is reported as locked and not read.
pub trait TargetDirScanner {
    fn snapshot(&self, target_dir: &str) -> TargetSnapshot;
    /// Removes every path of the plan; returns the paths that could not be removed, with why.
    fn remove(&self, plan: &TrimPlan) -> Vec<TrimFailure>;
    fn release(&self, target_dir: &str);
}

// vhco:port TargetRegistry { list() -> Vec<String>; record(String) -> bool; forget(String) -> bool }
// vhco:about The target directories the wrapper has served, so trim without a path and the automatic run know where to look.
pub trait TargetRegistry {
    fn list(&self) -> Vec<String>;
    fn record(&self, target_dir: &str) -> bool;
    fn forget(&self, target_dir: &str) -> bool;
}
