use crate::domain::{EnvEntry, ScrubReport, SourceClosure};
use std::path::PathBuf;

// vhco:domain DepInfo { paths: Vec<PathBuf>; env: Vec<EnvEntry> }
// vhco:about Everything a compilation read, as rustc reported it: the source files its `mod` declarations reached, and the environment variables it consulted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepInfo {
    pub paths: Vec<PathBuf>,
    pub env: Vec<EnvEntry>,
}

// vhco:port ClosureStore { load(String) -> Option<SourceClosure>; save(SourceClosure) -> bool }
// vhco:about Remembers what a compilation read, keyed by its fast key. The store is a cache of a prediction, never an authority: losing it costs a recompile, never correctness.
pub trait ClosureStore {
    fn load(&self, fast_key: &str) -> Option<SourceClosure>;
    fn save(&self, closure: &SourceClosure) -> bool;
}

// vhco:port ClosureScrubber { scrub(bool) -> ScrubReport }
// vhco:about Finds saved closure records that still hold environment values (written by v0.3.4–v0.3.10) and, unless asked only to count, rewrites them with names only. A record that cannot be read or rewritten is counted as failed and left as it is (PROP-2026-0008 C-02).
pub trait ClosureScrubber {
    fn scrub(&self, dry_run: bool) -> ScrubReport;
}

// vhco:port PathProbe { presence(PathBuf) -> PathPresence }
// vhco:about One metadata lookup: is anything at this path? It never reads content and never follows a final symlink.
pub trait PathProbe {
    fn presence(&self, path: &std::path::Path) -> crate::domain::PathPresence;
}

// vhco:port DepInfoWriter { write(PathBuf, String) -> Result<(), String> }
// vhco:about Publishes rendered dep-info text at its destination as one atomic replacement, so Cargo never reads a partial file. The error is internal context for the caller, never shown with the file's contents.
pub trait DepInfoWriter {
    fn write(&self, destination: &std::path::Path, text: &str) -> Result<(), String>;
}

// vhco:port DepInfoReader { read(PathBuf) -> Option<DepInfo> }
// vhco:about Reads the source paths and environment reads out of a rustc `.d` dependency-info file. rustc enumerates both for us, so the wrapper never reimplements module resolution or guesses which variables a crate consulted.
pub trait DepInfoReader {
    fn read(&self, dep_info: &std::path::Path) -> Option<DepInfo>;
}
