use crate::domain::ContentHash;
use crate::features::invocation::SourceDigester;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Extensions of files inside a `-L` directory that can affect a compilation.
/// Anything else in a search path (headers, scripts, READMEs) is not linked.
const LIBRARY_EXTENSIONS: &[&str] = &["a", "so", "dylib", "dll", "lib", "rlib", "rmeta", "o"];

/// Above this many entries a search directory is treated as unenumerable. The
/// bound exists so a `-L` pointing at a huge system directory cannot turn every
/// invocation into a directory walk; the caller refuses to cache instead, which
/// is the conservative direction.
const MAX_DIRECTORY_ENTRIES: usize = 256;

// vhco:infra Blake3SourceDigester -- content digests of files the compiler reads
// vhco:file read source files, dependency artifacts and search-path libraries to digest them
pub struct Blake3SourceDigester;

impl Blake3SourceDigester {
    fn hash_file(path: &Path, hasher: &mut blake3::Hasher) -> Option<()> {
        let mut file = File::open(path).ok()?;
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            let read = file.read(&mut buffer).ok()?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Some(())
    }
}

impl SourceDigester for Blake3SourceDigester {
    fn digest(&self, path: &Path) -> Option<ContentHash> {
        let mut hasher = blake3::Hasher::new();
        Self::hash_file(path, &mut hasher)?;
        Some(ContentHash::new(hasher.finalize().to_hex().to_string()))
    }

    fn digest_directory(&self, path: &Path) -> Option<ContentHash> {
        // Collect first so the digest is stable regardless of readdir order.
        let mut entries: Vec<_> = std::fs::read_dir(path)
            .ok()?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().is_file())
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| LIBRARY_EXTENSIONS.contains(&ext))
            })
            .map(|entry| entry.path())
            .collect();

        // Refuse rather than key on a subset: an unbounded directory would make
        // the cost unpredictable, and a truncated walk would silently omit
        // inputs that can change the link.
        if entries.len() > MAX_DIRECTORY_ENTRIES {
            return None;
        }

        entries.sort();
        let mut hasher = blake3::Hasher::new();
        for entry in &entries {
            // The file NAME is part of the digest: a library renamed within a
            // search directory is linked differently even if its bytes match.
            hasher.update(entry.file_name()?.to_string_lossy().as_bytes());
            Self::hash_file(entry, &mut hasher)?;
        }
        Some(ContentHash::new(hasher.finalize().to_hex().to_string()))
    }
}
