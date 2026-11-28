use crate::domain::{
    BuildKey, Manifest, ObservedDigests, OutputFile, RestorePlan, StorePlan, Strategy,
};
use crate::features::cache::BundleStore;
use crate::features::materialize::materialize_file;
use std::path::{Path, PathBuf};

// vhco:infra BundleStoreFs -- cached compilation outputs on disk
// vhco:file write and read cache entries under the global cache directory
// vhco:about Stores whole bundles per build key. A stored output is placed with the same strategy ladder as a restore (hardlink, reflink, copy), so on one device the cache entry IS the producer's file; each output's BLAKE3 digest is recorded and re-checked before restore.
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

        let linker = crate::infra::FsMaterializer;
        let mut outputs = Vec::with_capacity(plan.files.len());
        for file in &plan.files {
            let source = plan.source_dir.join(&file.relative_name);
            let destination = staging.join("files").join(&file.relative_name);
            // invariant link-ingest (PROP-2026-0011) -- store an output by the same strategy ladder a restore uses (hardlink, reflink, copy). Copying here wrote every artifact to disk twice: once in the producing project's target/ and once in the cache. On one device a hard link makes the cache entry the producer's own file, so the bytes exist once
            if materialize_file(self.strategy, &source, &destination, &linker).is_none() {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(format!(
                    "storing {}: no placement strategy succeeded",
                    file.relative_name
                ));
            }
            // invariant record-digest (PROP-2026-0011) -- hash the staged file and keep the digest in the manifest, so a restore can tell whether the file still holds what was stored. Without it a hard-linked object rewritten in place would be served silently
            let digest = match hash_file(&destination) {
                Some(digest) => digest,
                None => {
                    let _ = std::fs::remove_dir_all(&staging);
                    return Err(format!("hashing {}: unreadable", file.relative_name));
                }
            };
            outputs.push(OutputFile {
                digest,
                ..file.clone()
            });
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
            outputs,
        };
        let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        let temp = entry.join("manifest.json.tmp");
        std::fs::write(&temp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, self.manifest_path(&plan.build_key)).map_err(|e| e.to_string())?;

        let _ = files_dir;
        Ok(())
    }

    fn digest_outputs(&self, key: &BuildKey, names: &[String]) -> ObservedDigests {
        let files_dir = self.entry_dir(key).join("files");
        names
            .iter()
            .map(|name| (name.clone(), hash_file(&files_dir.join(name))))
            .collect()
    }

    fn discard(&self, key: &BuildKey) -> bool {
        let dir = self.entry_dir(key);
        std::fs::remove_dir_all(&dir).is_ok() || !dir.exists()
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
            // Cargo rebuilds a unit whose outputs are older than a direct
            // dependency's rlib/rmeta or than its own build-script run. A hard
            // link carries the cache object's mtime, so it must be raised to the
            // newest of those inputs. It is raised only that far, and never
            // lowered: the inode is shared with the cache and with every other
            // target directory holding this entry, and moving it to "now" made
            // their next builds recompile (INC-2026-0007, PROP-2026-0013).
            if let Some(not_before) = plan.not_before_ns {
                raise_mtime(&placement.destination, not_before);
            }
        }
        Ok(())
    }
}

/// BLAKE3 of a file's bytes as lowercase hex, streamed so memory stays flat for
/// multi-hundred-megabyte rlibs. `None` if the file cannot be read.
fn hash_file(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Some(hasher.finalize().to_hex().to_string())
}

/// Raise `path`'s mtime to `not_before_ns` (ns since the Unix epoch) if it is
/// older; an equal or newer mtime is left alone. A failure is ignored: the
/// next build may then recompile that unit, never use a wrong artifact.
fn raise_mtime(path: &Path, not_before_ns: i128) {
    let Some(not_before) = system_time_from_ns(not_before_ns) else {
        return;
    };
    let Ok(current) = std::fs::metadata(path).and_then(|m| m.modified()) else {
        return;
    };
    if current >= not_before {
        return;
    }
    let _ = std::fs::File::open(path)
        .and_then(|file| file.set_times(std::fs::FileTimes::new().set_modified(not_before)));
}

fn system_time_from_ns(ns: i128) -> Option<std::time::SystemTime> {
    let ns = u64::try_from(ns).ok()?;
    std::time::SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(ns))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}
