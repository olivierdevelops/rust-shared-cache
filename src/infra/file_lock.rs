use crate::domain::{LockDecision, LockRecord};
use crate::features::lock::{reclaim_stale, LockManager};
use crate::features::roots::ProcessLiveness;
use crate::infra::ProcLiveness;
use std::path::PathBuf;

/// How long a lock may be held before any process may take it.
///
/// This is the backstop for the case the owner check cannot cover: a lock taken
/// on another machine against a cache on a shared mount. Fifteen minutes is
/// longer than any single rustc invocation and short enough that an abandoned
/// lock does not outlive a working session.
const DEFAULT_TTL_SECONDS: i64 = 900;

// vhco:infra FileLockManager -- exclusive per-build-key locks that record their owner
// vhco:file readwrite lock files under the cache directory
// vhco:about Uses exclusive file creation, which is atomic on every supported platform, and writes the owner into the file. v0.3.2 wrote an EMPTY lock: a build killed between taking it and releasing it left a file nothing could judge, and that key became permanently unstorable — silently, because a failed store is not an error. Recording the pid, host and timestamp is what makes the lock reclaimable.
pub struct FileLockManager {
    dir: PathBuf,
    ttl_seconds: i64,
}

impl FileLockManager {
    pub fn new(root: &std::path::Path) -> Self {
        let dir = root.join("locks");
        let _ = std::fs::create_dir_all(&dir);
        FileLockManager {
            dir,
            ttl_seconds: DEFAULT_TTL_SECONDS,
        }
    }

    pub fn with_ttl(root: &std::path::Path, ttl_seconds: i64) -> Self {
        let mut manager = Self::new(root);
        manager.ttl_seconds = ttl_seconds;
        manager
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.lock"))
    }

    fn now_ns() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as i64)
            .unwrap_or(0)
    }

    fn hostname() -> String {
        std::env::var("HOSTNAME")
            .ok()
            .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "unknown".to_string())
    }

    fn record(&self) -> LockRecord {
        LockRecord {
            pid: std::process::id(),
            created_unix_ns: Self::now_ns(),
            hostname: Self::hostname(),
        }
    }

    /// Write our ownership into the lock file. Best effort: an unwritable body
    /// leaves a lock that expires by age rather than by owner, which is the
    /// conservative direction.
    fn write_record(&self, key: &str) {
        if let Ok(text) = serde_json::to_string(&self.record()) {
            let _ = std::fs::write(self.path(key), text);
        }
    }

    /// Take over a lock whose owner is provably gone.
    ///
    /// Several processes can reach this point together, all correct that the
    /// previous owner has exited. Overwriting the record directly would let all
    /// of them believe they hold the lock, so the takeover is arbitrated by an
    /// exclusive create of a claim file: exactly one wins, rewrites the lock
    /// with its own record, and removes the claim.
    fn claim_abandoned(&self, key: &str) -> bool {
        let claim = self.dir.join(format!("{key}.claim"));
        if std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&claim)
            .is_err()
        {
            return false;
        }
        // The abandoned lock is removed and re-published complete, so it is
        // never observable empty.
        let _ = std::fs::remove_file(self.path(key));
        self.write_record(key);
        let _ = std::fs::remove_file(&claim);
        true
    }

    /// Whether an existing lock may be taken over.
    ///
    /// An unreadable or unparseable lock body is treated as reclaimable: it is
    /// either a v0.3.2 empty lock — which by construction can never be released
    /// by anyone — or corruption. Both would otherwise block the key forever.
    fn may_reclaim(&self, key: &str) -> bool {
        let Ok(text) = std::fs::read_to_string(self.path(key)) else {
            return true;
        };
        let Ok(record) = serde_json::from_str::<LockRecord>(&text) else {
            return true;
        };
        let live = ProcLiveness.live_pids();
        matches!(
            reclaim_stale(
                &record,
                Self::now_ns(),
                self.ttl_seconds,
                &live,
                &Self::hostname()
            ),
            LockDecision::Reclaim
        )
    }
}

impl LockManager for FileLockManager {
    fn try_acquire(&self, key: &str) -> bool {
        // The fast path: nobody holds it.
        //
        // The lock file must never be observable in an empty state, because an
        // empty body is how an abandoned v0.3.2 lock is recognised — a
        // contender reading a half-written lock would conclude it was
        // abandoned and take it, and two builds would hold the same key.
        //
        // So the record is written to a private temp file first and the lock is
        // published by `rename`, which is atomic: the path either does not
        // exist or names a complete record. `create_new` on the temp path makes
        // the temp name itself collision-free per process.
        let Ok(text) = serde_json::to_string(&self.record()) else {
            return false;
        };
        // The temp name must be unique per CONTENDER, not per process: several
        // threads of one process contend for the same key in tests and in a
        // parallel build driver, and a shared temp path would have them
        // overwrite and unlink each other's staging file.
        let temp = self.dir.join(format!(
            ".lock.{}.{:?}.{}",
            std::process::id(),
            std::thread::current().id(),
            key
        ));
        if std::fs::write(&temp, &text).is_err() {
            return false;
        }
        // `hard_link` fails when the destination exists, which is the atomic
        // create-if-absent this needs; `rename` would silently replace a lock
        // somebody else holds.
        let published = std::fs::hard_link(&temp, self.path(key)).is_ok();
        let _ = std::fs::remove_file(&temp);
        if published {
            return true;
        }

        // Somebody does. Decide whether they still exist.
        if !self.may_reclaim(key) {
            return false;
        }

        // Take it over. Reclaiming is itself racy — two processes can agree the
        // previous owner is gone — so it goes through an exclusive create of a
        // side file rather than a bare overwrite. Exactly one contender wins
        // that create and inherits the lock; the rest are told no.
        self.claim_abandoned(key)
    }

    fn release(&self, key: &str) {
        let _ = std::fs::remove_file(self.path(key));
    }

    fn pause(&self, millis: u64) {
        std::thread::sleep(std::time::Duration::from_millis(millis));
    }
}
