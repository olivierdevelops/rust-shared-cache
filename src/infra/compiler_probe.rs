use crate::domain::CompilerIdentity;
use std::path::Path;
use std::process::Command;

// vhco:infra CompilerProbe -- identifies the real rustc behind the wrapper
// vhco:file read the rustc binary to hash it
// vhco:arg invoke rustc -vV to read its version and host triple
pub struct CompilerProbe;

impl CompilerProbe {
    /// Hash the compiler binary and capture its version banner. Both matter:
    /// two toolchains can report the same version string yet differ in bytes.
    pub fn identify(&self, rustc: &Path) -> CompilerIdentity {
        let binary_hash = hash_file(rustc).unwrap_or_default();
        let output = Command::new(rustc).arg("-vV").output().ok();
        let banner = output
            .as_ref()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();

        let host = banner
            .lines()
            .find_map(|line| line.strip_prefix("host: "))
            .unwrap_or("unknown")
            .trim()
            .to_string();
        let version = banner
            .lines()
            .next()
            .unwrap_or("unknown")
            .trim()
            .to_string();

        CompilerIdentity {
            binary_hash,
            version,
            host,
        }
    }
}

fn hash_file(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Some(hasher.finalize().to_hex().to_string())
}
