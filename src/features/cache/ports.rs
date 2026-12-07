use crate::domain::{
    BuildKey, Manifest, ObservedDigests, OutputFile, ProbeState, RestorePlan, ScannedFile,
    StorePlan,
};
use std::path::Path;

// vhco:port BundleStore { load_manifest(BuildKey) -> Option<Manifest>; store(StorePlan) -> bool; restore(RestorePlan) -> bool; digest_outputs(BuildKey, Vec<String>) -> Vec<String>; discard(BuildKey) -> bool; load_diagnostics(BuildKey) -> Option<Vec<String>> }
// vhco:about Durable storage of cached compilation outputs, keyed by build key.
pub trait BundleStore {
    fn load_manifest(&self, key: &BuildKey) -> Option<Manifest>;
    fn store(&self, plan: &StorePlan) -> Result<(), String>;
    fn restore(&self, plan: &RestorePlan) -> Result<(), String>;
    /// BLAKE3 (lowercase hex) of each named file of the entry as it is on disk
    /// now; `None` for a file that is missing or unreadable.
    fn digest_outputs(&self, key: &BuildKey, names: &[String]) -> ObservedDigests;
    /// Remove one entry. Returns whether it is gone.
    fn discard(&self, key: &BuildKey) -> bool;
    /// The diagnostics record stored with an own crate's entry, one string per line; `None` when
    /// there is none or it cannot be read (PROP-2026-0012 IO-02).
    fn load_diagnostics(&self, key: &BuildKey) -> Option<Vec<String>>;
}

// vhco:port OutputScanner { scan(PathBuf) -> Vec<OutputFile> }
// vhco:about Discovers which files a compilation actually produced in its output directory.
pub trait OutputScanner {
    fn scan(&self, dir: &Path, prefix: &str) -> Vec<OutputFile>;
}

// vhco:port ByteSearch { contains(PathBuf, Vec<u8>) -> Result<bool, String> }
// vhco:about Whether a file contains a byte sequence anywhere, read in bounded chunks. Used to prove a stored artifact does not carry the absolute target-directory path.
pub trait ByteSearch {
    /// `Ok(true)` if `needle` occurs in `file`, including across read-chunk
    /// boundaries; `Err` with the I/O error text when the file cannot be read,
    /// or when `needle` is empty or longer than 4096 bytes.
    fn contains(&self, file: &Path, needle: &[u8]) -> Result<bool, String>;
}

// vhco:port FileProbe { digest(PathBuf) -> Option<String>; scan(PathBuf) -> Option<ScannedFile>; state(PathBuf) -> ProbeState }
// vhco:about Reads what a C compile depends on (PROP-2026-0020 R3, R11, R12): a file's BLAKE3, a file scanned for time macros and __has_include names, and whether a probed path holds a file now.
pub trait FileProbe {
    /// BLAKE3 (lowercase hex) of a regular file; `None` when it is missing or unreadable.
    fn digest(&self, path: &Path) -> Option<String>;
    /// The file read once: digest, mtime, time macros, `__has_include` names; `None` when unreadable.
    fn scan(&self, path: &Path) -> Option<ScannedFile>;
    /// `Present(digest)` for a regular file, `Absent` for nothing or a directory.
    fn state(&self, path: &Path) -> ProbeState;
}
