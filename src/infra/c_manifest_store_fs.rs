use crate::domain::{BuildKey, CManifest, CVariant};
use std::path::PathBuf;

// vhco:infra FsCManifestStore -- the variants stored under each C compile's direct key
// vhco:file readwrite <cache>/rust-cache/c-manifests/<ab>/<direct key>.json (PROP-2026-0020 IO-03)
pub struct FsCManifestStore {
    root: PathBuf,
}

impl FsCManifestStore {
    pub fn new(root: PathBuf) -> Self {
        FsCManifestStore { root }
    }

    fn path(&self, key: &BuildKey) -> PathBuf {
        self.root
            .join("c-manifests")
            .join(&key.hex[..2])
            .join(format!("{}.json", key.hex))
    }

    /// The manifest, or `None` when there is none, it is unreadable, or of another schema.
    pub fn load(&self, key: &BuildKey) -> Option<CManifest> {
        let text = std::fs::read_to_string(self.path(key)).ok()?;
        let manifest: CManifest = serde_json::from_str(&text).ok()?;
        (manifest.schema == CManifest::SCHEMA).then_some(manifest)
    }

    /// Put `variant` first (at most `CManifest::MAX_VARIANTS` kept). The caller holds the direct
    /// key's lock. Written to a temporary file and renamed, so a reader sees the old or the new
    /// manifest, never half of one. False when it could not be written.
    pub fn append(&self, key: &BuildKey, variant: CVariant) -> bool {
        let manifest = self.load(key).unwrap_or_default().with_variant(variant);
        let path = self.path(key);
        let Some(parent) = path.parent() else {
            return false;
        };
        let Ok(text) = serde_json::to_string(&manifest) else {
            return false;
        };
        let temp = parent.join(format!(".{}.{}.tmp", key.hex, std::process::id()));
        std::fs::create_dir_all(parent).is_ok()
            && std::fs::write(&temp, text).is_ok()
            && std::fs::rename(&temp, &path).is_ok()
    }

    /// Mark the manifest used now, so `gc` keeps it (a failure is ignored).
    pub fn touch(&self, key: &BuildKey) {
        if let Ok(file) = std::fs::File::options().append(true).open(self.path(key)) {
            let _ = file.set_modified(std::time::SystemTime::now());
        }
    }

    /// Delete manifests not used for `older_than_secs`; how many were (or, dry, would be) deleted.
    pub fn delete_unused(&self, older_than_secs: i64, now_secs: i64, dry_run: bool) -> usize {
        let mut deleted = 0;
        let Ok(shards) = std::fs::read_dir(self.root.join("c-manifests")) else {
            return 0;
        };
        for shard in shards.flatten() {
            let Ok(files) = std::fs::read_dir(shard.path()) else {
                continue;
            };
            for file in files.flatten() {
                let modified = file
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64);
                if modified.is_some_and(|m| now_secs - m > older_than_secs)
                    && (dry_run || std::fs::remove_file(file.path()).is_ok())
                {
                    deleted += 1;
                }
            }
        }
        deleted
    }
}
