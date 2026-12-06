use crate::domain::{ContentHash, FileIdentity, HashedFile};
use crate::features::observe::ContentHasher;
use std::fs::File;
use std::io::Read;
use std::path::Path;

// vhco:infra Blake3Hasher -- streams files from disk and BLAKE3-hashes them
// vhco:file read artifact files from the project target directory
pub struct Blake3Hasher;

impl Blake3Hasher {
    /// 1 MiB — large enough to keep syscall overhead low on multi-hundred-MB rlibs,
    /// small enough that memory stays flat regardless of artifact size.
    const CHUNK: usize = 1024 * 1024;
}

impl ContentHasher for Blake3Hasher {
    fn hash_file(&self, path: &Path) -> Option<HashedFile> {
        let mut file = File::open(path).ok()?;
        let metadata = file.metadata().ok()?;

        let mut hasher = blake3::Hasher::new();
        let mut buffer = vec![0u8; Self::CHUNK];
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }

        Some(HashedFile {
            hash: ContentHash::new(hasher.finalize().to_hex().to_string()),
            size: metadata.len(),
            identity: file_identity(&metadata),
        })
    }
}

#[cfg(unix)]
fn file_identity(metadata: &std::fs::Metadata) -> FileIdentity {
    let facts = crate::infra::platform::file_facts(metadata);
    FileIdentity {
        device: facts.device,
        inode: facts.file_id,
    }
}

#[cfg(windows)]
fn file_identity(metadata: &std::fs::Metadata) -> FileIdentity {
    use std::os::windows::fs::MetadataExt;
    // Windows exposes these only on nightly as of 1.96; absent them we report
    // "unknown" (0,0), which analyze_duplication treats as a distinct file.
    let _ = metadata;
    FileIdentity {
        device: 0,
        inode: 0,
    }
}
