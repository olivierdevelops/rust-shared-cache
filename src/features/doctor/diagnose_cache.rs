use crate::domain::{
    DoctorReport, EntryUsage, FsCapabilities, PolicyResolution, RemapPlan, Strategy,
};
use std::path::Path;

// vhco:usecase doctor.diagnose_cache(capabilities: FsCapabilities, strategy: Strategy, entries: Vec<EntryUsage>, policy: PolicyResolution, remap: RemapPlan) -> DoctorReport
// vhco:label Diagnose the cache
// vhco:about Reports the facts that decide whether the cache can work, including the one failure mode users will otherwise hit blind.
pub fn diagnose_cache(
    cache_dir: &Path,
    capabilities: &FsCapabilities,
    strategy: Strategy,
    entries: &[EntryUsage],
    policy: &PolicyResolution,
    remap: &RemapPlan,
) -> DoctorReport {
    let mut warnings = Vec::new();

    // vhco:todo report-rejected-overrides -- a tuning variable that was refused is the reason the cache behaves differently from what its owner asked for, so each is reported with its raw value and why it was refused
    for rejected in &policy.rejected {
        warnings.push(rejected.message());
    }

    // vhco:todo report-capabilities -- a user seeing no disk saving needs to know whether links were even possible, so the probed capabilities and the selected strategy are always reported
    if !capabilities.same_device {
        warnings.push(
            "cache and target are on different devices; hard links are impossible and \
             materialization will copy"
                .to_string(),
        );
    }
    if !capabilities.reflink && strategy != Strategy::Hardlink {
        warnings.push(
            "this filesystem does not support reflinks; copy-on-write sharing is unavailable"
                .to_string(),
        );
    }

    // vhco:todo warn-hardlink-shared-inode -- a hard-linked artifact shares an inode with the cache object, and cache objects are NOT read-only, so a tool that rewrites an artifact in place changes the cached copy too. The user must be told that, told that restore re-checks every file's digest and refuses a changed entry, and told how to opt out
    if strategy == Strategy::Hardlink {
        warnings.push(
            "hard-linked artifacts share an inode with the cache: a tool that rewrites one in \
             place changes the cached copy too. Restore checks every file's digest and refuses \
             a changed entry, so the change is detected, never served. Set \
             RUST_CACHE_MATERIALIZE=copy if your pipeline rewrites artifacts"
                .to_string(),
        );
    }

    // vhco:todo state-the-residual-environment-gap -- the key covers every environment variable rustc REPORTS reading, but a proc macro that calls std::env::var while expanding reads it in its own process, where rustc never sees it. That is a real and unclosed hole, so it is stated rather than left for a user to discover through a wrong artifact
    warnings.push(
        "compile-time environment is keyed from what rustc reports (env!, option_env!, and \
         build-script cargo:rustc-env). A proc macro that calls std::env::var while expanding \
         is NOT reported and therefore not keyed: add such variables to extra_env_keys"
            .to_string(),
    );

    // vhco:todo report-reclaimable -- the cache's apparent size and the bytes held only by the cache differ once entries are hard-linked from projects, and gc's cap applies to the second, so both are reported
    DoctorReport {
        cache_dir: cache_dir.to_path_buf(),
        capabilities: *capabilities,
        strategy,
        entry_count: entries.len(),
        total_bytes: entries.iter().map(|entry| entry.size).sum(),
        reclaimable_bytes: entries.iter().map(|entry| entry.reclaimable_bytes).sum(),
        policy: policy.clone(),
        remap: remap.clone(),
        warnings,
        // Filled by the surface, which owns the closure store adapter.
        closures: crate::domain::ScrubReport::default(),
        // Filled by the surface, which owns the environment and config adapters.
        version: String::new(),
        wrapper: crate::domain::WrapperStatus::default(),
        auto_gc: crate::domain::AutoGcStatus::default(),
        disabled: false,
        platform: String::new(),
        c_route: crate::domain::CRouteStatus::default(),
    }
}
