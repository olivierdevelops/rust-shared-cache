use crate::features::invocation::TargetDirLocator;
use std::path::{Path, PathBuf};

// vhco:infra FsTargetDirLocator -- finds the Cargo target directory that contains an output directory
// vhco:file look for the CACHEDIR.TAG file Cargo writes at the root of every target directory
// vhco:about Cargo marks a target directory with a CACHEDIR.TAG file. Walking up from --out-dir to the nearest directory that holds one finds the target directory without being told where it is, so CARGO_TARGET_DIR and custom build directories work the same way.
pub struct FsTargetDirLocator;

impl TargetDirLocator for FsTargetDirLocator {
    fn locate(&self, out_dir: &Path) -> Option<PathBuf> {
        out_dir
            .ancestors()
            .find(|dir| dir.join("CACHEDIR.TAG").is_file())
            .map(Path::to_path_buf)
    }
}
