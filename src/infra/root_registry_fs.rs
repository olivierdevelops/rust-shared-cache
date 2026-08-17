use crate::domain::GcRoot;
use crate::features::roots::RootRegistry;
use std::path::PathBuf;

// vhco:infra FsRootRegistry -- declared readers of cache entries
// vhco:about One file per (process, entry) under `roots/`. A restoring build writes one before it reads and removes it after; collection reads them and declines to sweep what a live build is using. Deliberately not a lock: the collector never blocks the builder.
// vhco:file readwrite the GC root declarations under the cache root
pub struct FsRootRegistry {
    dir: PathBuf,
}

impl FsRootRegistry {
    pub fn new(root: &std::path::Path) -> Self {
        let dir = root.join("roots");
        let _ = std::fs::create_dir_all(&dir);
        FsRootRegistry { dir }
    }

    fn path_for(&self, root: &GcRoot) -> PathBuf {
        self.dir.join(format!("{}.{}.json", root.pid, root.key))
    }
}

impl RootRegistry for FsRootRegistry {
    fn list(&self) -> Vec<GcRoot> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            // A malformed root file is ignored rather than trusted. The cost of
            // ignoring one is that GC may collect an entry a build is reading,
            // which the build survives as a miss; the cost of trusting garbage
            // would be an entry pinned forever.
            .filter_map(|text| serde_json::from_str(&text).ok())
            .collect()
    }

    fn register(&self, root: &GcRoot) -> bool {
        let Ok(text) = serde_json::to_string(root) else {
            return false;
        };
        std::fs::write(self.path_for(root), text).is_ok()
    }

    fn unregister(&self, root: &GcRoot) -> bool {
        std::fs::remove_file(self.path_for(root)).is_ok()
    }
}
