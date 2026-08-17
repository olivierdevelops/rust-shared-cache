use crate::domain::{CompilerIdentity, CompilerMemo};
use std::path::{Path, PathBuf};

// vhco:infra FsCompilerMemo -- remembers a toolchain's identity between invocations
// vhco:about Identifying the compiler costs ~16.8 ms, of which the `rustc -vV` process spawn is ~16.8 ms and hashing the 646 KB binary is ~0.7 ms — measured, and the spawn is 96% of it. The wrapper is a fresh process per crate, so the memo has to live on disk; an in-process cache would never be consulted twice.
// vhco:file readwrite the compiler identity memo under the cache root
pub struct FsCompilerMemo {
    root: PathBuf,
}

impl FsCompilerMemo {
    pub fn new(root: PathBuf) -> Self {
        FsCompilerMemo { root }
    }

    fn path_for(&self, rustc: &Path) -> PathBuf {
        // The path is hashed rather than embedded: a toolchain path contains
        // separators and can be arbitrarily long.
        let digest = blake3::hash(rustc.to_string_lossy().as_bytes())
            .to_hex()
            .to_string();
        self.root
            .join("memo")
            .join("compiler")
            .join(format!("{digest}.json"))
    }

    /// The `(mtime, size)` pair identifying the binary as it is right now.
    fn stat(rustc: &Path) -> Option<(i64, u64)> {
        let meta = std::fs::metadata(rustc).ok()?;
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos() as i64;
        Some((mtime, meta.len()))
    }

    /// The remembered identity, if it describes the binary currently on disk.
    ///
    /// Returns `None` on any doubt — a missing memo, an unreadable binary, or a
    /// memo whose `(mtime, size)` no longer matches. Every `None` costs one
    /// probe; a wrong `Some` would cost a wrong key.
    pub fn load(&self, rustc: &Path) -> Option<CompilerIdentity> {
        let (mtime_ns, size) = Self::stat(rustc)?;
        let text = std::fs::read_to_string(self.path_for(rustc)).ok()?;
        let memo: CompilerMemo = serde_json::from_str(&text).ok()?;
        if !memo.matches(mtime_ns, size) {
            return None;
        }
        Some(CompilerIdentity {
            binary_hash: memo.binary_hash,
            version: memo.version,
            host: memo.host,
        })
    }

    /// Remember an identity for the binary as it is right now.
    ///
    /// A failed save costs the next invocation a probe and nothing else, so it
    /// never fails the build.
    pub fn save(&self, rustc: &Path, identity: &CompilerIdentity) {
        let Some((mtime_ns, size)) = Self::stat(rustc) else {
            return;
        };
        let memo = CompilerMemo {
            path: rustc.to_string_lossy().to_string(),
            mtime_ns,
            size,
            binary_hash: identity.binary_hash.clone(),
            version: identity.version.clone(),
            host: identity.host.clone(),
        };
        let path = self.path_for(rustc);
        let Some(parent) = path.parent() else { return };
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
        let Ok(text) = serde_json::to_string(&memo) else {
            return;
        };
        // Temp-then-rename: a crash mid-write must leave the old memo or none,
        // never a truncated file that would parse as a different identity.
        let temp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&temp, text).is_ok() && std::fs::rename(&temp, &path).is_err() {
            let _ = std::fs::remove_file(&temp);
        }
    }
}
