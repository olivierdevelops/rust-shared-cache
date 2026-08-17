use crate::domain::{BuildKey, Manifest, RestorePlan, StorePlan, Strategy};
use crate::features::cache::BundleStore;
use crate::features::materialize::materialize_file;
use std::path::{Path, PathBuf};

// vhco:infra BundleStoreFs -- cached compilation outputs on disk
// vhco:file write and read cache entries under the global cache directory
// vhco:about Milestone 2 stores whole bundles. Content-addressed objects arrive in Milestone 3; the store interface is shaped so that change stays internal.
pub struct BundleStoreFs {
    root: PathBuf,
    /// How restored files are placed. Hard links make one physical copy serve
    /// every project; copy is the always-available fallback.
    strategy: Strategy,
}

impl BundleStoreFs {
    pub fn new(root: PathBuf) -> Self {
        BundleStoreFs {
            root,
            strategy: Strategy::Copy,
        }
    }

    /// Materialize restored files with this strategy.
    pub fn with_strategy(root: PathBuf, strategy: Strategy) -> Self {
        BundleStoreFs { root, strategy }
    }

    pub fn default_root() -> PathBuf {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("rust-cache")
    }

    /// Two-character fanout, as Git uses: a single directory holding hundreds of
    /// thousands of entries is a real performance cliff on ext4.
    fn entry_dir(&self, key: &BuildKey) -> PathBuf {
        self.root
            .join("invocations")
            .join(&key.hex[..2])
            .join(&key.hex)
    }

    fn manifest_path(&self, key: &BuildKey) -> PathBuf {
        self.entry_dir(key).join("manifest.json")
    }
}

impl BundleStore for BundleStoreFs {
    fn load_manifest(&self, key: &BuildKey) -> Option<Manifest> {
        let text = std::fs::read_to_string(self.manifest_path(key)).ok()?;
        let manifest: Manifest = serde_json::from_str(&text).ok()?;
        // An entry keyed under an older schema must never be reused.
        if manifest.schema_version != BuildKey::SCHEMA_VERSION {
            return None;
        }
        Some(manifest)
    }

    fn store(&self, plan: &StorePlan) -> Result<(), String> {
        let entry = self.entry_dir(&plan.build_key);
        let files_dir = entry.join("files");
        let staging = entry.with_extension("staging");

        // Write everything into a staging directory first, so a crash can never
        // leave a half-written entry visible.
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(staging.join("files")).map_err(|e| e.to_string())?;

        for file in &plan.files {
            let source = plan.source_dir.join(&file.relative_name);
            let destination = staging.join("files").join(&file.relative_name);
            std::fs::copy(&source, &destination)
                .map_err(|e| format!("copying {}: {e}", source.display()))?;
        }

        std::fs::create_dir_all(entry.parent().unwrap_or(&self.root)).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&entry);
        std::fs::rename(&staging, &entry).map_err(|e| e.to_string())?;

        // The manifest is written LAST. Its presence is therefore proof that
        // every file it names is already in place — crash recovery needs no
        // repair pass, only the absence of a manifest.
        let manifest = Manifest {
            schema_version: BuildKey::SCHEMA_VERSION,
            build_key: plan.build_key.clone(),
            crate_name: plan.crate_name.clone(),
            outputs: plan.files.clone(),
        };
        let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        let temp = entry.join("manifest.json.tmp");
        std::fs::write(&temp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, self.manifest_path(&plan.build_key)).map_err(|e| e.to_string())?;

        let _ = files_dir;
        Ok(())
    }

    fn restore(&self, plan: &RestorePlan) -> Result<(), String> {
        let files_dir = self.entry_dir(&plan.build_key).join("files");

        // Verify the whole set is present before writing anything: a partial
        // restore would leave Cargo with an inconsistent output directory.
        for placement in &plan.placements {
            if !files_dir.join(&placement.relative_name).is_file() {
                return Err(format!(
                    "cache entry incomplete: {}",
                    placement.relative_name
                ));
            }
        }

        let linker = crate::infra::FsMaterializer;
        for placement in &plan.placements {
            let source = files_dir.join(&placement.relative_name);
            if let Some(parent) = placement.destination.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let used = materialize_file(self.strategy, &source, &placement.destination, &linker)
                .ok_or_else(|| format!("could not materialize {}", placement.relative_name))?;
            // A hard link shares the cache object's inode, so its mode is the
            // object's and must not be rewritten -- doing so would change the
            // permissions of the shared copy every other project sees.
            if used != Strategy::Hardlink {
                set_mode(&placement.destination, placement.mode);
            }
            // Cargo decides freshness by comparing an artifact's mtime against
            // its fingerprint. A hard link carries the cache object's original
            // mtime, which predates the fingerprint Cargo is about to write, so
            // without this the unit is judged stale and rebuilt -- silently
            // discarding the hit. Touching the shared inode updates the cache
            // object too, which is harmless: mtime is not part of any build key.
            touch(&placement.destination);
        }
        Ok(())
    }
}

/// Set a file's modification time to now.
fn touch(path: &Path) {
    let now = std::time::SystemTime::now();
    let _ = std::fs::File::open(path).and_then(|file| {
        file.set_times(
            std::fs::FileTimes::new()
                .set_accessed(now)
                .set_modified(now),
        )
    });
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}
