use crate::domain::ContentHash;
use crate::features::invocation::SourceDigester;
use std::fs::File;
use std::io::Read;
use std::path::Path;

// vhco:infra Blake3SourceDigester -- content digests of files the compiler reads
// vhco:file read source files and dependency artifacts to digest them
pub struct Blake3SourceDigester;

impl SourceDigester for Blake3SourceDigester {
    fn digest(&self, path: &Path) -> Option<ContentHash> {
        let mut file = File::open(path).ok()?;
        let mut hasher = blake3::Hasher::new();
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Some(ContentHash::new(hasher.finalize().to_hex().to_string()))
    }
}
