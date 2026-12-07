use crate::domain::{BuildKey, Consumer, ExplainedEntry, Explanation, Manifest};
use crate::features::explain::ExplainStore;
use crate::infra::entry_store::directory_usage;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A record larger than this is not written (IO-01).
const MAX_EXPLANATION_BYTES: usize = 1 << 20;
/// A consumer record younger than this is not rewritten (IO-02).
const TOUCH_INTERVAL_SECS: i64 = 3600;
/// At most this many consumer records per entry; the oldest is replaced.
const MAX_CONSUMERS: usize = 1024;
/// Scratch names tried per write (IO-04).
const MAX_ATTEMPTS: usize = 16;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// `<entry>/cost.json` (PROP-2026-0010 IO-01). Unknown fields are ignored.
#[derive(serde::Serialize, serde::Deserialize)]
struct Cost {
    compile_ms: u64,
}

// vhco:infra FsExplainStore -- reads and writes explain.json and consumers/<t>.json beside each cache entry, and lists every current-schema entry for why/align
// vhco:about Every write is a create-new scratch file renamed into place, so a reader sees a whole record or none. Every failure is swallowed into `false`: these records explain the cache, they never decide what it serves.
// vhco:file write `<entry>/explain.json`, `<entry>/consumers/<t>.json` and `<entry>/cost.json` via `.explain-<pid>-<n>.tmp` / `consumers/.<t>-<pid>-<n>.tmp` / `.cost-<pid>-<n>.tmp`; read every `<cache>/invocations/<hh>/<key>/manifest.json`
pub struct FsExplainStore {
    root: PathBuf,
}

impl FsExplainStore {
    pub fn new(root: PathBuf) -> Self {
        FsExplainStore { root }
    }

    fn invocations(&self) -> PathBuf {
        self.root.join("invocations")
    }

    fn entry_dir(&self, key: &BuildKey) -> PathBuf {
        self.invocations()
            .join(&key.hex[..2.min(key.hex.len())])
            .join(&key.hex)
    }

    /// `<t>`: the first 16 hex characters of BLAKE3 of the absolute target dir.
    fn consumer_name(target_dir: &Path) -> String {
        let hash = blake3::hash(target_dir.as_os_str().as_encoded_bytes());
        hash.to_hex()[..16].to_string()
    }

    fn read_entry(&self, dir: &Path) -> Option<ExplainedEntry> {
        let text = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
        let manifest: Manifest = serde_json::from_str(&text).ok()?;
        if manifest.schema_version != BuildKey::SCHEMA_VERSION {
            return None;
        }
        let explanation = std::fs::read_to_string(dir.join("explain.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Explanation>(&text).ok())
            .filter(|record| record.schema == Explanation::SCHEMA);
        let mut consumers = Vec::new();
        if let Ok(files) = std::fs::read_dir(dir.join("consumers")) {
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !name.ends_with(".json") {
                    continue;
                }
                if let Some(consumer) = std::fs::read_to_string(file.path())
                    .ok()
                    .and_then(|text| serde_json::from_str::<Consumer>(&text).ok())
                {
                    consumers.push(consumer);
                }
            }
        }
        consumers.sort_by(|a, b| a.target_dir.cmp(&b.target_dir));
        let mut output_digests: Vec<String> = manifest
            .outputs
            .iter()
            .filter(|output| output.digest.len() >= 16)
            .map(|output| output.digest[..16].to_string())
            .collect();
        output_digests.sort();
        output_digests.dedup();
        let compile_ms = std::fs::read_to_string(dir.join("cost.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Cost>(&text).ok())
            .map(|cost| cost.compile_ms);
        // A C compile's entry keeps the compiler's stderr in the same record; it is not an own
        // crate (PROP-2026-0020, PLAN-2026-0026 decision 10).
        let own_crate =
            dir.join("diagnostics.jsonl").is_file() && !manifest.crate_name.starts_with("c:");
        Some(ExplainedEntry {
            key: manifest.build_key.hex,
            crate_name: manifest.crate_name,
            allocated_bytes: directory_usage(dir).0,
            explanation,
            consumers,
            output_digests,
            compile_ms,
            own_crate,
        })
    }
}

impl ExplainStore for FsExplainStore {
    fn save_explanation(&self, key: &BuildKey, record: &Explanation) -> bool {
        let Ok(text) = serde_json::to_string(record) else {
            return false;
        };
        if text.len() > MAX_EXPLANATION_BYTES || record.crate_name.is_empty() {
            return false;
        }
        let dir = self.entry_dir(key);
        publish(&dir, ".explain", &dir.join("explain.json"), &text)
    }

    fn touch_consumer(&self, key: &BuildKey, target_dir: &Path, now: i64) -> bool {
        let dir = self.entry_dir(key).join("consumers");
        let name = Self::consumer_name(target_dir);
        let destination = dir.join(format!("{name}.json"));
        // At most one write per (entry, target dir) per hour: the hit path pays
        // one stat, not a write, on every rebuild within the hour.
        if let Some(age) = age_secs(&destination, now) {
            if age < TOUCH_INTERVAL_SECS {
                return false;
            }
        } else {
            if std::fs::create_dir_all(&dir).is_err() {
                return false;
            }
            evict_oldest_if_full(&dir);
        }
        let record = Consumer {
            target_dir: target_dir.to_string_lossy().to_string(),
            last_used: now,
        };
        let Ok(text) = serde_json::to_string(&record) else {
            return false;
        };
        publish(&dir, &format!(".{name}"), &destination, &text)
    }

    fn record_cost(&self, key: &BuildKey, compile_ms: u64) -> bool {
        let dir = self.entry_dir(key);
        let Ok(text) = serde_json::to_string(&Cost { compile_ms }) else {
            return false;
        };
        publish(&dir, ".cost", &dir.join("cost.json"), &text)
    }

    fn load_all(&self) -> Vec<ExplainedEntry> {
        let mut entries = Vec::new();
        let Ok(shards) = std::fs::read_dir(self.invocations()) else {
            return entries;
        };
        for shard in shards.flatten() {
            let Ok(keys) = std::fs::read_dir(shard.path()) else {
                continue;
            };
            for key in keys.flatten() {
                let path = key.path();
                if path.extension().is_some() {
                    continue; // `<key>.staging`
                }
                if let Some(entry) = self.read_entry(&path) {
                    entries.push(entry);
                }
            }
        }
        entries.sort_by(|a, b| a.key.cmp(&b.key));
        entries
    }
}

/// Seconds since `path` was last written, or `None` when it does not exist.
fn age_secs(path: &Path, now: i64) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let secs = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    Some(now - secs)
}

/// Keep at most MAX_CONSUMERS - 1 records before a new one is added.
fn evict_oldest_if_full(dir: &Path) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    let mut records: Vec<(std::time::SystemTime, PathBuf)> = files
        .flatten()
        .filter(|f| {
            let name = f.file_name().to_string_lossy().to_string();
            !name.starts_with('.') && name.ends_with(".json")
        })
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    if records.len() < MAX_CONSUMERS {
        return;
    }
    records.sort();
    for (_, path) in records.iter().take(records.len() + 1 - MAX_CONSUMERS) {
        let _ = std::fs::remove_file(path);
    }
}

/// Write `text` to a create-new scratch file `<dir>/<stem>-<pid>-<n>.tmp`, then
/// rename it over `destination`. Only this call's scratch file is ever removed.
fn publish(dir: &Path, stem: &str, destination: &Path, text: &str) -> bool {
    let pid = std::process::id();
    for _ in 0..MAX_ATTEMPTS {
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let scratch = dir.join(format!("{stem}-{pid}-{counter}.tmp"));
        let file = crate::infra::platform::private(&mut std::fs::OpenOptions::new())
            .write(true)
            .create_new(true)
            .open(&scratch);
        let mut file = match file {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        };
        let ok = file.write_all(text.as_bytes()).is_ok()
            && file.flush().is_ok()
            && std::fs::rename(&scratch, destination).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&scratch);
        }
        return ok;
    }
    false
}
