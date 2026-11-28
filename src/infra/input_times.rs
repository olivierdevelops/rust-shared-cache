use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

// vhco:infra input_times -- reads the modification times of the inputs Cargo compares a unit's outputs against
// vhco:about Cargo rebuilds a unit whose outputs are older than a direct dependency's rlib/rmeta (each --extern file) or, for a package with a build script, than that script's run (`output` and `invoked.timestamp` in OUT_DIR's parent). A restored hit's files must be at least that new and need be no newer (PROP-2026-0013).
// vhco:file stat each --extern path and the two build-script run files; nothing is read or written
/// Modification times in nanoseconds since the Unix epoch. A path that cannot
/// be read is skipped.
pub fn input_mtimes_ns(externs: &[PathBuf], out_dir: Option<&Path>) -> Vec<i128> {
    let run_files = out_dir
        .and_then(Path::parent)
        .map(|build| vec![build.join("output"), build.join("invoked.timestamp")])
        .unwrap_or_default();
    externs
        .iter()
        .chain(run_files.iter())
        .filter_map(|path| mtime_ns(path))
        .collect()
}

fn mtime_ns(path: &Path) -> Option<i128> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(UNIX_EPOCH).ok()?;
    i128::try_from(since.as_nanos()).ok()
}
