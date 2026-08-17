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
