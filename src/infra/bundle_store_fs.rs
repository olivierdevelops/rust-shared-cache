use crate::domain::{
    BuildKey, Manifest, MarkEdge, ObservedDigests, OutputFile, RestorePlan, StorePlan, Strategy,
};
use crate::features::cache::BundleStore;
use crate::features::materialize::materialize_file;
use std::path::{Path, PathBuf};

// vhco:infra BundleStoreFs -- cached compilation outputs on disk
// vhco:file write and read cache entries under the global cache directory, the digest index `by-digest/<pp>/<prefix>` and the mark `<entry>/feeds-build-script`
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
        // PROP-2026-0017 R10: XDG_CACHE_HOME, else ~/.cache (Linux) or ~/Library/Caches (macOS).
        crate::infra::platform::cache_base().join("rust-cache")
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

    /// `<root>/by-digest/<first 2 hex>/<16-hex prefix>`: which entry produced a
    /// file with this digest prefix (PROP-2026-0014 IO-01).
    fn digest_record(&self, prefix: &str) -> PathBuf {
        self.root.join("by-digest").join(&prefix[..2]).join(prefix)
    }

    fn mark_path(&self, key: &BuildKey) -> PathBuf {
        self.entry_dir(key).join("feeds-build-script")
    }

    /// Record which entry produced each of its outputs, unless already recorded.
    /// Called on store and on every hit, so entries stored by older versions are
    /// indexed the first time they are used. A failure is ignored: the entry is
    /// then never marked, which is v0.5.2's behaviour.
    pub fn index_outputs(&self, manifest: &Manifest) {
        for output in &manifest.outputs {
            let Some(prefix) = digest_prefix(&output.digest) else {
                continue;
            };
            let record = self.digest_record(&prefix);
            if std::fs::read_to_string(&record).ok().as_deref()
                == Some(manifest.build_key.hex.as_str())
            {
                continue;
            }
            let Some(parent) = record.parent() else {
                continue;
            };
            if std::fs::create_dir_all(parent).is_err() {
                continue;
            }
            let temp = parent.join(format!(".{prefix}.{}.tmp", std::process::id()));
            if std::fs::write(&temp, &manifest.build_key.hex).is_ok() {
                let _ = std::fs::rename(&temp, &record);
            }
            let _ = std::fs::remove_file(&temp);
        }
    }

    /// Mark an entry as feeding a build script (PROP-2026-0014 IO-02).
    pub fn mark(&self, key: &BuildKey) {
        let path = self.mark_path(key);
        if !path.exists() {
            let _ = std::fs::write(path, b"");
        }
    }

    pub fn is_marked(&self, key: &BuildKey) -> bool {
        self.mark_path(key).exists()
    }

    /// The entry that produced a file with this digest prefix, with its own
    /// dependency digest prefixes. `None` for a missing or stale record: the
    /// entry is gone, or no longer holds a file with that digest.
    pub fn lookup_digest(&self, prefix: &str) -> Option<MarkEdge> {
        if prefix.len() != 16 || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let hex = std::fs::read_to_string(self.digest_record(prefix)).ok()?;
        let key = BuildKey::new(hex.trim());
        if key.hex.len() < 2
            || !key
                .hex
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return None;
        }
        let manifest = self.load_manifest(&key)?;
        if !manifest
            .outputs
            .iter()
            .any(|o| o.digest.starts_with(prefix))
        {
            return None;
        }
        let externs = std::fs::read_to_string(self.entry_dir(&key).join("explain.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<ExternsOnly>(&text).ok())
            .map(|record| record.externs.into_iter().map(|e| e.digest).collect())
            .unwrap_or_default();
        Some(MarkEdge {
            digest: prefix.to_string(),
            key,
            externs,
        })
    }

    /// Every edge reachable from `roots` through the index and the entries'
    /// recorded dependencies; each digest is read once.
    pub fn edges_below(&self, roots: &[String]) -> Vec<MarkEdge> {
        let mut seen = std::collections::HashSet::new();
        let mut pending: Vec<String> = roots.to_vec();
        let mut edges = Vec::new();
        while let Some(prefix) = pending.pop() {
            if !seen.insert(prefix.clone()) {
                continue;
            }
            if let Some(edge) = self.lookup_digest(&prefix) {
                pending.extend(edge.externs.iter().cloned());
                edges.push(edge);
            }
        }
        edges
    }

    /// Remove index records whose entry is gone or no longer holds the digest
    /// (PROP-2026-0014 C-04). Returns how many were (or, dry run, would be) removed.
    pub fn prune_digest_index(&self, dry_run: bool) -> usize {
        let mut removed = 0;
        let Ok(fans) = std::fs::read_dir(self.root.join("by-digest")) else {
            return 0;
        };
        for fan in fans.flatten() {
            let Ok(records) = std::fs::read_dir(fan.path()) else {
                continue;
            };
            for record in records.flatten() {
                let name = record.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                if self.lookup_digest(&name).is_none() {
                    removed += 1;
                    if !dry_run {
                        let _ = std::fs::remove_file(record.path());
                    }
                }
            }
        }
        removed
    }
}

/// The fields of `explain.json` the mark walk needs.
#[derive(serde::Deserialize)]
struct ExternsOnly {
    #[serde(default)]
    externs: Vec<crate::domain::ExternDigest>,
}

fn digest_prefix(digest: &str) -> Option<String> {
    (digest.len() >= 16 && digest.is_char_boundary(16)).then(|| digest[..16].to_string())
}

/// An own crate's recorded stderr lines, inside its entry (PROP-2026-0012 IO-02).
const DIAGNOSTICS_FILE: &str = "diagnostics.jsonl";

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

        // An own crate's diagnostics record goes in with the files, so the entry is published
        // with its record or not at all (PROP-2026-0012 R4).
        if let Some(lines) = &plan.diagnostics {
            let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
            if let Err(error) = std::fs::write(staging.join(DIAGNOSTICS_FILE), text) {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(format!("writing the diagnostics record: {error}"));
            }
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
        self.index_outputs(&manifest);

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

    fn load_diagnostics(&self, key: &BuildKey) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(self.entry_dir(key).join(DIAGNOSTICS_FILE)).ok()?;
        Some(text.lines().map(String::from).collect())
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
            // An entry that feeds a build script, with a file older than this
            // target directory needs: give this directory its own copy, set to
            // the bound. Raising the shared inode instead would make every other
            // checkout see its build script's inputs as newer than its last run
            // of it, and re-run the script (PROP-2026-0014 C-03). A failed copy
            // falls through to link and raise, as v0.5.2 did.
            if plan.isolate {
                if let Some(not_before) = plan.not_before_ns {
                    if mtime_ns(&source).is_some_and(|current| current < not_before)
                        && copy_with_mtime(
                            &source,
                            &placement.destination,
                            placement.mode,
                            not_before,
                        )
                    {
                        continue;
                    }
                }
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
    let _ = crate::infra::platform::set_modified(path, not_before);
}

fn mtime_ns(path: &Path) -> Option<i128> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i128::try_from(since.as_nanos()).ok()
}

/// Copy `source` to `destination` as a new file (scratch name, then rename over
/// whatever is there), with `mode` and mtime `not_before_ns`. False on failure,
/// with nothing left behind.
fn copy_with_mtime(source: &Path, destination: &Path, mode: u32, not_before_ns: i128) -> bool {
    let Some(time) = system_time_from_ns(not_before_ns) else {
        return false;
    };
    let Some(name) = destination.file_name() else {
        return false;
    };
    let scratch = destination.with_file_name(format!(
        ".{}.rsc-copy-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    let placed = std::fs::copy(source, &scratch).is_ok()
        && crate::infra::platform::set_modified(&scratch, time).is_ok()
        && {
            set_mode(&scratch, mode);
            std::fs::rename(&scratch, destination).is_ok()
        };
    if !placed {
        let _ = std::fs::remove_file(&scratch);
    }
    placed
}

fn system_time_from_ns(ns: i128) -> Option<std::time::SystemTime> {
    let ns = u64::try_from(ns).ok()?;
    std::time::SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(ns))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    let _ = crate::infra::platform::set_mode(path, mode);
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}
