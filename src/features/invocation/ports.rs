use crate::domain::{ContentHash, FlagSpec};
use std::path::{Path, PathBuf};

// vhco:port FlagRegistry { lookup(String) -> Option<FlagSpec> }
// vhco:about The set of rustc flags we understand. A flag absent from it makes an invocation uncacheable.
pub trait FlagRegistry {
    fn lookup(&self, flag: &str) -> Option<FlagSpec>;
}

// vhco:port SourceDigester { digest(PathBuf) -> Option<ContentHash>; digest_directory(PathBuf) -> Option<ContentHash> }
// vhco:about Content digest of a file the compiler reads, so keys follow bytes rather than paths. `digest_directory` covers the inputs reachable from a search path (`-L`, `--sysroot`), which are compilation inputs even though no single path names them.
pub trait SourceDigester {
    fn digest(&self, path: &Path) -> Option<ContentHash>;

    /// Digest the library-like files directly inside a search directory.
    ///
    /// Returns `None` when the directory cannot be enumerated or is larger than
    /// the adapter's bound — the caller turns that into a cache refusal rather
    /// than keying on a subset of the inputs.
    fn digest_directory(&self, path: &Path) -> Option<ContentHash>;
}

// vhco:port TargetDirLocator { locate(PathBuf) -> Option<PathBuf> }
// vhco:about Finds the Cargo target directory that contains a compilation's output directory, or nothing when it cannot be established.
pub trait TargetDirLocator {
    fn locate(&self, out_dir: &Path) -> Option<PathBuf>;
}
