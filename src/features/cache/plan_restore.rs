use crate::domain::{Manifest, Placement, RestorePlan};
use std::path::Path;

// vhco:usecase cache.plan_restore(manifest: Manifest, out_dir: PathBuf, input_mtimes_ns: Vec<i128>, feeds_build_script: bool, links_compiled_locally: bool) -> RestorePlan
// vhco:label Plan how to restore a hit
// vhco:about Works out where every cached file must land for this particular invocation, and how new its mtime must be for Cargo to accept it here.
pub fn plan_restore(
    manifest: &Manifest,
    out_dir: &Path,
    input_mtimes_ns: &[i128],
    feeds_build_script: bool,
    links_compiled_locally: bool,
) -> RestorePlan {
    let placements = manifest
        .outputs
        .iter()
        .map(|output| Placement {
            // vhco:todo reconstruct-paths -- join the current output directory with the stored relative name, so cached artifacts land exactly where this invocation expects them
            destination: out_dir.join(&output.relative_name),
            relative_name: output.relative_name.clone(),
            // vhco:todo preserve-mode -- carry the stored mode across; an executable that loses its executable bit breaks the build that depends on it
            mode: output.mode,
        })
        .collect();

    RestorePlan {
        build_key: manifest.build_key.clone(),
        placements,
        // vhco:todo raise-not-reset -- carry the newest input mtime as the lower bound, so the restore raises each shared file only as far as Cargo's freshness check in THIS target directory needs, never to now, and never disturbs another checkout more than that
        not_before_ns: input_mtimes_ns.iter().copied().max(),
        // vhco:todo isolate-build-script-inputs -- mark the plan for isolation when the entry feeds a build script, so a file that needs a newer mtime becomes this target directory's own copy instead of moving the inode every other checkout shares; that move made the other checkout re-run its build scripts, C compiles included
        // vhco:todo isolate-where-links-are-compiled -- also mark the plan for isolation when this platform compiles linked outputs (proc-macro dylibs, binaries) in every target directory instead of restoring them: there a locally compiled proc macro keeps its own time, so raising a dependency inode it shares with other checkouts makes their proc macro look stale and recompile, with every crate that uses it (PLAN-2026-0023 W-1)
        isolate: feeds_build_script || links_compiled_locally,
    }
}
