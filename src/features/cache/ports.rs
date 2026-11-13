use crate::domain::{BuildKey, Manifest, OutputFile, RestorePlan, StorePlan};
use std::path::Path;

// vhco:port BundleStore { load_manifest(BuildKey) -> Option<Manifest>; store(StorePlan) -> bool; restore(RestorePlan) -> bool; digest_outputs(BuildKey, Vec<String>) -> Vec<String>; discard(BuildKey) -> bool }
// vhco:about Durable storage of cached compilation outputs, keyed by build key.
pub trait BundleStore {
    fn load_manifest(&self, key: &BuildKey) -> Option<Manifest>;
    fn store(&self, plan: &StorePlan) -> Result<(), String>;
    fn restore(&self, plan: &RestorePlan) -> Result<(), String>;
    /// BLAKE3 (lowercase hex) of each named file of the entry as it is on disk
    /// now; `None` for a file that is missing or unreadable.
    fn digest_outputs(&self, key: &BuildKey, names: &[String]) -> Vec<(String, Option<String>)>;
    /// Remove one entry. Returns whether it is gone.
    fn discard(&self, key: &BuildKey) -> bool;
}

// vhco:port OutputScanner { scan(PathBuf) -> Vec<OutputFile> }
// vhco:about Discovers which files a compilation actually produced in its output directory.
pub trait OutputScanner {
    fn scan(&self, dir: &Path, prefix: &str) -> Vec<OutputFile>;
}
