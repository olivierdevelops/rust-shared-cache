use crate::features::trim::TargetRegistry;
use std::path::{Path, PathBuf};

// vhco:infra FsTargetRegistry -- the target directories the wrapper has served
// vhco:file one file per target directory, <cache>/targets/<16-hex BLAKE3 of the path>, holding the absolute path
// vhco:about The wrapper records each target directory once (a `stat` when the record exists), so `trim` without a path and the automatic run know where to look. Records whose directory no longer validates are forgotten by trim (PROP-2026-0016 IO-01).
pub struct FsTargetRegistry {
    dir: PathBuf,
}

impl FsTargetRegistry {
    pub fn new(cache_root: &Path) -> Self {
        Self {
            dir: cache_root.join("targets"),
        }
    }

    fn record_path(&self, target_dir: &str) -> PathBuf {
        let hex = blake3::hash(target_dir.as_bytes()).to_hex();
        self.dir.join(&hex.as_str()[..16])
    }
}

impl TargetRegistry for FsTargetRegistry {
    fn list(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<String> = entries
            .flatten()
            .filter(|entry| !entry.file_name().to_string_lossy().contains('.'))
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            .map(|text| text.trim_end_matches('\n').to_string())
            .filter(|path| Path::new(path).is_absolute())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn record(&self, target_dir: &str) -> bool {
        if !Path::new(target_dir).is_absolute() {
            return false;
        }
        let path = self.record_path(target_dir);
        if path.exists() {
            return true;
        }
        let _ = std::fs::create_dir_all(&self.dir);
        let scratch = self.dir.join(format!(
            "{}.tmp-{}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            std::process::id()
        ));
        std::fs::write(&scratch, format!("{target_dir}\n")).is_ok()
            && std::fs::rename(&scratch, &path).is_ok()
    }

    fn forget(&self, target_dir: &str) -> bool {
        std::fs::remove_file(self.record_path(target_dir)).is_ok()
    }
}
