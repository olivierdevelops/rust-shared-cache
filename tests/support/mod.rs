#![allow(dead_code)] // each test binary compiles all fakes but uses only a subset

//! Fakes for the observe ports. Use cases are pure, so every test drives them
//! through these rather than touching a real filesystem or database.
use rust_shared_cache::domain::*;
use rust_shared_cache::features::observe::{
    ArtifactLister, Clock, ContentHasher, ObservationStore,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct FakeLister {
    pub existing: Vec<PathBuf>,
}

impl ArtifactLister for FakeLister {
    fn exists(&self, path: &Path) -> bool {
        self.existing.iter().any(|p| p == path)
    }
}

/// Maps a path to (content hash, size, identity).
pub struct FakeHasher {
    pub files: HashMap<PathBuf, (String, u64, FileIdentity)>,
}

impl ContentHasher for FakeHasher {
    fn hash_file(&self, path: &Path) -> Option<HashedFile> {
        self.files
            .get(path)
            .map(|(hex, size, identity)| HashedFile {
                hash: ContentHash::new(hex.clone()),
                size: *size,
                identity: *identity,
            })
    }
}

#[derive(Default)]
pub struct FakeStore {
    pub rows: Mutex<Vec<Observation>>,
    pub fail: bool,
}

impl ObservationStore for FakeStore {
    fn insert(&self, observation: &Observation) -> Result<ObservationId, String> {
        if self.fail {
            return Err("store unavailable".into());
        }
        let mut rows = self.rows.lock().unwrap();
        let id = ObservationId {
            value: rows.len() as i64 + 1,
        };
        let mut stored = observation.clone();
        stored.id = id;
        rows.push(stored);
        Ok(id)
    }

    fn all(&self) -> Result<Vec<Observation>, String> {
        if self.fail {
            return Err("store unavailable".into());
        }
        Ok(self.rows.lock().unwrap().clone())
    }
}

pub struct FixedClock(pub i64);

impl Clock for FixedClock {
    fn now_unix(&self) -> i64 {
        self.0
    }
}

/// Build a hashed artifact concisely.
pub fn artifact(
    package: &str,
    path: &str,
    kind: ArtifactKind,
    hash: &str,
    size: u64,
    identity: (u64, u64),
) -> HashedArtifact {
    HashedArtifact {
        artifact: ArtifactRef {
            package_name: package.to_string(),
            package_version: "1.0.0".to_string(),
            path: PathBuf::from(path),
            kind,
            profile: "dev".to_string(),
        },
        hash: ContentHash::new(hash),
        size,
        identity: FileIdentity {
            device: identity.0,
            inode: identity.1,
        },
    }
}

use rust_shared_cache::domain::FlagSpec;
use rust_shared_cache::features::invocation::{FlagRegistry, SourceDigester};
use rust_shared_cache::features::lock::LockManager;
use std::sync::atomic::{AtomicU32, Ordering};

/// The real rustc flag set, so parser tests exercise production behaviour.
pub struct TestRegistry;

impl FlagRegistry for TestRegistry {
    fn lookup(&self, flag: &str) -> Option<FlagSpec> {
        rust_shared_cache::infra::RustcFlagRegistry::new().lookup(flag)
    }
}

/// Digests a path by hashing the path string, so tests need no real files.
pub struct PathDigester;

impl SourceDigester for PathDigester {
    fn digest(&self, path: &std::path::Path) -> Option<ContentHash> {
        Some(ContentHash::new(
            blake3::hash(path.to_string_lossy().as_bytes())
                .to_hex()
                .to_string(),
        ))
    }

    fn digest_directory(&self, path: &std::path::Path) -> Option<ContentHash> {
        self.digest(path)
    }
}

/// Digests each path to a value the test dictates, and reports `None` for any
/// path it was not told about — which is how a real digester reports a file
/// that no longer exists.
pub struct RecordedDigester {
    contents: HashMap<PathBuf, String>,
}

impl RecordedDigester {
    pub fn new(entries: &[(&str, &str)]) -> Self {
        RecordedDigester {
            contents: entries
                .iter()
                .map(|(path, content)| (PathBuf::from(path), content.to_string()))
                .collect(),
        }
    }
}

impl SourceDigester for RecordedDigester {
    fn digest(&self, path: &std::path::Path) -> Option<ContentHash> {
        self.contents
            .get(path)
            .map(|content| ContentHash::new(blake3::hash(content.as_bytes()).to_hex().to_string()))
    }

    fn digest_directory(&self, path: &std::path::Path) -> Option<ContentHash> {
        self.digest(path)
    }
}

/// Digests every path to one fixed value, so two projects' paths look identical.
pub struct ConstantDigester;

impl SourceDigester for ConstantDigester {
    fn digest(&self, _path: &std::path::Path) -> Option<ContentHash> {
        Some(ContentHash::new("constant"))
    }

    fn digest_directory(&self, _path: &std::path::Path) -> Option<ContentHash> {
        Some(ContentHash::new("constant-dir"))
    }
}

/// Grants the lock a fixed number of times, then refuses.
pub struct CountingLocks {
    pub remaining: AtomicU32,
    /// Every delay the use case asked for, recorded instead of spent — so a
    /// test can assert the backoff without waiting for it.
    pub pauses: Mutex<Vec<u64>>,
}

impl CountingLocks {
    pub fn new(grants: u32) -> Self {
        CountingLocks {
            remaining: AtomicU32::new(grants),
            pauses: Mutex::new(Vec::new()),
        }
    }
}

impl LockManager for CountingLocks {
    fn try_acquire(&self, _key: &str) -> bool {
        self.remaining
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
    }
    fn release(&self, _key: &str) {}
    fn pause(&self, millis: u64) {
        self.pauses.lock().unwrap().push(millis);
    }
}
