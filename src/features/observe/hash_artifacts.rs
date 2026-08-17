use super::ports::ContentHasher;
use crate::domain::{ArtifactRef, HashedArtifact};

// vhco:usecase observe.hash_artifacts(refs: Vec<ArtifactRef>) -> Vec<HashedArtifact> needs ContentHasher
// vhco:label Content-hash each artifact
// vhco:about Attaches a BLAKE3 digest, byte size, and physical identity to every artifact.
pub fn hash_artifacts(refs: &[ArtifactRef], hasher: &dyn ContentHasher) -> Vec<HashedArtifact> {
    let mut hashed = Vec::with_capacity(refs.len());

    for artifact in refs {
        // vhco:todo hash-each -- BLAKE3 by streaming; a large rlib must never be held in memory whole
        let Some(file) = hasher.hash_file(&artifact.path) else {
            // A file that vanished between listing and hashing is simply not observed.
            continue;
        };
        // vhco:todo record-size -- carry size and (device, inode) forward; the report is measured in bytes and must recognise hard links
        hashed.push(HashedArtifact {
            artifact: artifact.clone(),
            hash: file.hash,
            size: file.size,
            identity: file.identity,
        });
    }

    hashed
}
