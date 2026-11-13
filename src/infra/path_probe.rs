use crate::domain::PathPresence;
use crate::features::closure::PathProbe;
use std::path::Path;

// vhco:infra FsPathProbe -- answers whether a path exists with one metadata lookup that does not follow a final symlink
// vhco:about The module-layout guard needs proof of ABSENCE. Only "not found" is that proof; a permission error or a non-directory parent says nothing about whether rustc would see a file, so it is reported as Unknown and the guard refuses.
// vhco:file stat (lstat) each derived alternative module path; no content is read
pub struct FsPathProbe;

impl PathProbe for FsPathProbe {
    fn presence(&self, path: &Path) -> PathPresence {
        match std::fs::symlink_metadata(path) {
            Ok(_) => PathPresence::Present,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => PathPresence::Missing,
            Err(_) => PathPresence::Unknown,
        }
    }
}
