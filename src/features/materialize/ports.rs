use crate::domain::FsCapabilities;
use std::path::Path;

// vhco:port FsLinker { hardlink(PathBuf, PathBuf) -> bool; reflink(PathBuf, PathBuf) -> bool; copy(PathBuf, PathBuf) -> bool }
// vhco:about The three ways to place a file. Each reports whether it actually succeeded.
pub trait FsLinker {
    fn hardlink(&self, source: &Path, destination: &Path) -> bool;
    fn reflink(&self, source: &Path, destination: &Path) -> bool;
    fn copy(&self, source: &Path, destination: &Path) -> bool;
}

// vhco:port FsProbe { capabilities(PathBuf, PathBuf) -> FsCapabilities }
// vhco:about Discovers what the filesystem between the cache and a project supports.
pub trait FsProbe {
    fn capabilities(&self, cache: &Path, target: &Path) -> FsCapabilities;
}
