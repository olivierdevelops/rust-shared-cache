use crate::domain::{HashedFile, Observation, ObservationId};
use std::path::Path;

// vhco:port ArtifactLister { exists(PathBuf) -> bool }
// vhco:about Answers whether an artifact Cargo reported is actually present on disk.
pub trait ArtifactLister {
    fn exists(&self, path: &Path) -> bool;
}

// vhco:port ContentHasher { hash_file(PathBuf) -> Option<HashedFile> }
// vhco:about Streams a file and returns its content hash, byte size, and physical (device, inode) identity.
pub trait ContentHasher {
    fn hash_file(&self, path: &Path) -> Option<HashedFile>;
}

// vhco:port ObservationStore { insert(Observation) -> ObservationId; all() -> Vec<Observation> }
// vhco:about Durable record of past observations, so duplication can be aggregated across projects.
pub trait ObservationStore {
    fn insert(&self, observation: &Observation) -> Result<ObservationId, String>;
    fn all(&self) -> Result<Vec<Observation>, String>;
}

// vhco:port Clock { now_unix() -> i64 }
// vhco:about Wall-clock time, injected so observations are deterministic under test.
pub trait Clock {
    fn now_unix(&self) -> i64;
}
