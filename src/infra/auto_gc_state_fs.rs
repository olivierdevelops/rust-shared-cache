use crate::features::gc::AutoGcState;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

/// A lock older than this belongs to a gc that died; it is taken over.
const STALE_LOCK_SECS: i64 = 3600;

// vhco:infra FsAutoGcState -- the automatic gc's lock, last-start stamp and report under `<cache>/gc/`
// vhco:about The lock is a create-new file holding the pid, so two processes can never both take it. The stamp is an empty file whose modification time is the last start. Files are created 0600.
// vhco:file readwrite `<cache>/gc/lock`, `<cache>/gc/last-run`, `<cache>/gc/last-run.log`
pub struct FsAutoGcState {
    dir: PathBuf,
}

impl FsAutoGcState {
    pub fn new(cache_root: PathBuf) -> Self {
        FsAutoGcState {
            dir: cache_root.join("gc"),
        }
    }

    fn lock_path(&self) -> PathBuf {
        self.dir.join("lock")
    }

    fn stamp_path(&self) -> PathBuf {
        self.dir.join("last-run")
    }

    fn create_lock(&self) -> bool {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.lock_path());
        match file {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                true
            }
            Err(_) => false,
        }
    }
}

fn modified_secs(path: &std::path::Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64,
    )
}

impl AutoGcState for FsAutoGcState {
    fn last_run(&self) -> Option<i64> {
        modified_secs(&self.stamp_path())
    }

    fn mark_started(&self, now: i64) -> bool {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return false;
        }
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(self.stamp_path());
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(now.max(0) as u64);
        file.and_then(|file| file.set_modified(when)).is_ok()
    }

    fn try_lock(&self, now: i64) -> bool {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return false;
        }
        if self.create_lock() {
            return true;
        }
        let stale = modified_secs(&self.lock_path()).is_some_and(|at| now - at >= STALE_LOCK_SECS);
        if stale {
            let _ = std::fs::remove_file(self.lock_path());
            return self.create_lock();
        }
        false
    }

    fn unlock(&self) {
        let _ = std::fs::remove_file(self.lock_path());
    }

    fn write_log(&self, text: &str) -> bool {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return false;
        }
        let path = self.dir.join("last-run.log");
        let _ = std::fs::remove_file(&path);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .is_ok()
    }
}
