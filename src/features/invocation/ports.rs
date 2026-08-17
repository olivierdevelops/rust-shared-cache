use crate::domain::{ContentHash, FlagSpec};
use std::path::Path;

// vhco:port FlagRegistry { lookup(String) -> Option<FlagSpec> }
// vhco:about The set of rustc flags we understand. A flag absent from it makes an invocation uncacheable.
pub trait FlagRegistry {
    fn lookup(&self, flag: &str) -> Option<FlagSpec>;
}

// vhco:port SourceDigester { digest(PathBuf) -> Option<ContentHash> }
// vhco:about Content digest of a file the compiler reads, so keys follow bytes rather than paths.
pub trait SourceDigester {
    fn digest(&self, path: &Path) -> Option<ContentHash>;
}
