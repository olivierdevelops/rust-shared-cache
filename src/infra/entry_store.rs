use crate::domain::{BuildKey, EntryUsage};
use crate::features::gc::EntryEnumerator;
use std::path::{Path, PathBuf};

// vhco:infra FsEntryStore -- reads and removes cache entries for garbage collection
// vhco:file walk the invocations directory and delete evicted entries
pub struct FsEntryStore {
    root: PathBuf,
}

impl FsEntryStore {
    pub fn new(root: PathBuf) -> Self {
        FsEntryStore { root }
    }

    fn invocations(&self) -> PathBuf {
        self.root.join("invocations")
    }

    fn entry_dir(&self, key: &BuildKey) -> PathBuf {
        self.invocations().join(&key.hex[..2]).join(&key.hex)
    }
}

impl EntryEnumerator for FsEntryStore {
    fn entries(&self) -> Vec<EntryUsage> {
        let mut entries = Vec::new();
        let Ok(prefixes) = std::fs::read_dir(self.invocations()) else {
            return entries;
        };
        for prefix in prefixes.flatten() {
            let Ok(keys) = std::fs::read_dir(prefix.path()) else {
                continue;
            };
            for key_dir in keys.flatten() {
                let path = key_dir.path();
                let Some(hex) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                // Last use is the manifest's access time: it is touched on every
                // hit, which is exactly the signal least-recently-used needs.
                let manifest = path.join("manifest.json");
                let last_used = std::fs::metadata(&manifest)
                    .ok()
                    .and_then(|m| m.accessed().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let (size, reclaimable_bytes) = directory_usage(&path);
                entries.push(EntryUsage {
                    build_key: BuildKey::new(hex),
                    size,
                    reclaimable_bytes,
                    last_used,
                });
            }
        }
        entries
    }

    fn remove(&self, key: &BuildKey) -> bool {
        std::fs::remove_dir_all(self.entry_dir(key)).is_ok()
    }
}

// invariant block-accounting (PROP-2026-0011) -- size is allocated bytes (st_blocks * 512), not file length, because that is what the disk actually holds; reclaimable bytes are those of files with a single hard link, because a file also linked from a project's target/ survives the cache unlinking it
/// (allocated bytes, bytes held only by the cache) of every file under `path`.
pub(crate) fn directory_usage(path: &Path) -> (u64, u64) {
    let mut total = 0u64;
    let mut only_here = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                stack.push(entry.path());
            } else {
                let facts = crate::infra::platform::file_facts(&entry.path(), &metadata);
                let allocated = facts.allocated;
                total += allocated;
                if facts.links == 1 {
                    only_here += allocated;
                }
            }
        }
    }
    (total, only_here)
}
