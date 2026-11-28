use crate::domain::{DeleteReport, ScrubReport, SourceClosure};
use crate::features::closure::{redact_closure, ClosureScrubber, ClosureStore};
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

    fn touch(&self, fast_key: &str, now: i64) -> bool {
        let path = self.path_for(fast_key);
        let Some(modified) = modified_secs(&path) else {
            return false;
        };
        // At most one metadata write per record per day on the hit path.
        if now - modified < TOUCH_INTERVAL_SECS {
            return false;
        }
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(now.max(0) as u64);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(when))
            .is_ok()
    }
}

/// A record younger than this is not touched again (PROP-2026-0009 C-05).
const TOUCH_INTERVAL_SECS: i64 = 86_400;

fn modified_secs(path: &std::path::Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64,
    )
}

impl FsClosureStore {
    /// Every `<fast_key>.json` record, skipping scratch files.
    fn records(&self) -> Vec<PathBuf> {
        let mut records = Vec::new();
        let Ok(shards) = std::fs::read_dir(self.root.join("closures")) else {
            return records;
        };
        for shard in shards.flatten() {
            let Ok(files) = std::fs::read_dir(shard.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json") {
                    records.push(path);
                }
            }
        }
        records
    }
}

impl ClosureScrubber for FsClosureStore {
    fn delete_unused(&self, older_than_secs: i64, now: i64, dry_run: bool) -> DeleteReport {
        let mut report = DeleteReport::default();
        for path in self.records() {
            report.scanned += 1;
            let Some(modified) = modified_secs(&path) else {
                continue;
            };
            if older_than_secs <= 0 || now - modified <= older_than_secs {
                continue;
            }
            if dry_run || std::fs::remove_file(&path).is_ok() {
                report.deleted += 1;
            } else {
                report.failed += 1;
            }
        }
        report
    }

    fn scrub(&self, dry_run: bool) -> ScrubReport {
        let mut report = ScrubReport::default();
        let Ok(shards) = std::fs::read_dir(self.root.join("closures")) else {
            return report;
        };
        for shard in shards.flatten() {
            let Ok(files) = std::fs::read_dir(shard.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue; // `<fast_key>.tmp<pid>` scratch files
                }
                report.scanned += 1;
                let Some(record) = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|text| serde_json::from_str::<SourceClosure>(&text).ok())
                else {
                    report.failed += 1;
                    continue;
                };
                let holds_values = record
                    .env
                    .as_ref()
                    .is_some_and(|env| env.iter().any(|entry| entry.value.is_some()));
                if !holds_values {
                    continue;
                }
                report.holding += 1;
                if dry_run {
                    continue;
                }
                if ClosureStore::save(self, &redact_closure(record)) {
                    report.scrubbed += 1;
                } else {
                    report.failed += 1;
                }
            }
        }
        report
    }
}
