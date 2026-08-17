use crate::domain::{BuildKey, Manifest, OutputFile, RestorePlan, StorePlan};
use std::path::Path;

// vhco:port BundleStore { load_manifest(BuildKey) -> Option<Manifest>; store(StorePlan) -> bool; restore(RestorePlan) -> bool }
// vhco:about Durable storage of cached compilation outputs, keyed by build key.
pub trait BundleStore {
    fn load_manifest(&self, key: &BuildKey) -> Option<Manifest>;
    fn store(&self, plan: &StorePlan) -> Result<(), String>;
    fn restore(&self, plan: &RestorePlan) -> Result<(), String>;
}

// vhco:port OutputScanner { scan(PathBuf) -> Vec<OutputFile> }
// vhco:about Discovers which files a compilation actually produced in its output directory.
pub trait OutputScanner {
    fn scan(&self, dir: &Path, prefix: &str) -> Vec<OutputFile>;
}
