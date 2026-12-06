//! Other Unix systems: no clone, access times unknown, `~/.cache`. Not supported; compiles only.

use std::path::Path;

pub(super) fn default_cache_dir() -> &'static str {
    ".cache"
}

pub fn clone_file(_source: &Path, _destination: &Path) -> bool {
    false
}

pub fn prefer_clone() -> bool {
    false
}

pub fn access_times_maintained(_path: &Path) -> Option<bool> {
    None
}
