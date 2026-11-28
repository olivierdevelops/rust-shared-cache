use crate::features::invocation::TargetDirLocator;
use std::path::{Path, PathBuf};

// vhco:infra FsTargetDirLocator -- finds the Cargo target directory that contains an output directory
// vhco:file look for the CACHEDIR.TAG file Cargo writes at the root of every target directory it creates, else for the .rustc_info.json it writes into every target directory it uses
// vhco:about Walking up from --out-dir to the nearest directory that holds a Cargo marker finds the target directory without being told where it is, so CARGO_TARGET_DIR and custom build directories work the same way. CACHEDIR.TAG is written only when Cargo creates the directory; a directory that existed first (mkdir, a restored CI cache, a volume) has none, but Cargo still writes .rustc_info.json there before the first crate compiles (INC-2026-0006, PROP-2026-0010 C-01).
pub struct FsTargetDirLocator;

impl TargetDirLocator for FsTargetDirLocator {
    fn locate(&self, out_dir: &Path) -> Option<PathBuf> {
        nearest_with(out_dir, "CACHEDIR.TAG").or_else(|| nearest_with(out_dir, ".rustc_info.json"))
    }
}

/// The nearest ancestor of `out_dir` (itself included) holding a regular file `marker`.
fn nearest_with(out_dir: &Path, marker: &str) -> Option<PathBuf> {
    out_dir
        .ancestors()
        .find(|dir| dir.join(marker).is_file())
        .map(Path::to_path_buf)
}
