use crate::features::lock::LockManager;
use std::path::PathBuf;

// vhco:infra FileLockManager -- exclusive per-build-key locks
// vhco:file create and remove lock files under the cache directory
// vhco:about Uses exclusive file creation, which is atomic on every supported platform. A stale lock is bounded by the caller's attempt count, never by an unbounded wait.
pub struct FileLockManager {
    dir: PathBuf,
}

impl FileLockManager {
    pub fn new(root: &std::path::Path) -> Self {
        let dir = root.join("locks");
        let _ = std::fs::create_dir_all(&dir);
        FileLockManager { dir }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.lock"))
    }
}

impl LockManager for FileLockManager {
    fn try_acquire(&self, key: &str) -> bool {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.path(key))
            .is_ok()
    }

    fn release(&self, key: &str) {
        let _ = std::fs::remove_file(self.path(key));
    }
}
