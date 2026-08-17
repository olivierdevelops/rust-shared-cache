use crate::domain::SourceClosure;
use crate::features::closure::ClosureStore;
use std::path::PathBuf;

// vhco:infra FsClosureStore -- remembers which files each compilation read
// vhco:about Keyed by fast key, using the same two-character fanout as the invocation store so one directory never reaches millions of entries. The record is a cache of a prediction: deleting it costs a recompile, never correctness.
// vhco:file readwrite the closure records under the cache root
pub struct FsClosureStore {
    root: PathBuf,
}

impl FsClosureStore {
    pub fn new(root: PathBuf) -> Self {
        FsClosureStore { root }
    }

    fn path_for(&self, fast_key: &str) -> PathBuf {
        // Guard the slice: a malformed key must not panic the wrapper and take
        // the user's build down with it.
        let shard = fast_key.get(..2).unwrap_or("__");
        self.root
            .join("closures")
            .join(shard)
            .join(format!("{fast_key}.json"))
    }
}

impl ClosureStore for FsClosureStore {
    fn load(&self, fast_key: &str) -> Option<SourceClosure> {
        let text = std::fs::read_to_string(self.path_for(fast_key)).ok()?;
        // A corrupt record is discarded rather than trusted: the caller treats
        // `None` as "compile and re-record", which is always safe.
        serde_json::from_str(&text).ok()
    }

    fn save(&self, closure: &SourceClosure) -> bool {
        let path = self.path_for(&closure.fast_key);
        let Some(parent) = path.parent() else {
            return false;
        };
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
        let Ok(text) = serde_json::to_string(closure) else {
            return false;
        };
        // Write to a temp file and rename, so a crash mid-write leaves either
        // the old record or none — never a truncated one that would parse as a
        // shorter closure and key on a subset.
        let temp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&temp, text).is_err() {
            return false;
        }
        if std::fs::rename(&temp, &path).is_err() {
            let _ = std::fs::remove_file(&temp);
            return false;
        }
        true
    }
}
