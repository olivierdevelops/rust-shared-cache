use crate::domain::{OutputFile, OutputRole};
use crate::features::cache::OutputScanner;
use std::path::Path;

// vhco:infra FsOutputScanner -- finds the files a compilation produced
// vhco:file list the compiler's output directory
pub struct FsOutputScanner;

impl OutputScanner for FsOutputScanner {
    /// Outputs carry `-C extra-filename` in their name, so the prefix identifies
    /// this invocation's files among everything else sharing the directory.
    fn scan(&self, dir: &Path, prefix: &str) -> Vec<OutputFile> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut outputs = Vec::new();
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !prefix.is_empty() && !name.contains(prefix) {
                continue;
            }
            outputs.push(OutputFile {
                role: OutputRole::from_name(&name),
                relative_name: name,
                size: metadata.len(),
                mode: file_mode(&metadata),
                // Hashed by the store, which reads the file once it is in place.
                digest: String::new(),
            });
        }
        outputs.sort_by(|a, b| a.relative_name.cmp(&b.relative_name));
        outputs
    }
}

#[cfg(unix)]
fn file_mode(metadata: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode()
}

#[cfg(not(unix))]
fn file_mode(_metadata: &std::fs::Metadata) -> u32 {
    0o644
}
