use crate::domain::{DoctorReport, EntryUsage, FsCapabilities, Strategy};
use std::path::Path;

// vhco:usecase doctor.diagnose_cache(capabilities: FsCapabilities, strategy: Strategy, entries: Vec<EntryUsage>) -> DoctorReport
// vhco:label Diagnose the cache
// vhco:about Reports the facts that decide whether the cache can work, including the one failure mode users will otherwise hit blind.
pub fn diagnose_cache(
    cache_dir: &Path,
    capabilities: &FsCapabilities,
    strategy: Strategy,
    entries: &[EntryUsage],
) -> DoctorReport {
    let mut warnings = Vec::new();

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

    // vhco:todo warn-hardlink-readonly -- a hard-linked artifact shares an inode with an immutable cache object, so a tool that rewrites it in place gets a permission error; that is the safe failure, but the user must be told it is coming and how to opt out
    if strategy == Strategy::Hardlink {
        warnings.push(
            "hard-linked artifacts share an inode with a read-only cache object: a tool that \
             rewrites an artifact in place will get a permission error rather than corrupting \
             the shared copy. Use --materialize copy if your pipeline rewrites artifacts"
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

    // vhco:todo summarise-usage -- entry count and total size let the user see whether collection is keeping the cache within its cap
    DoctorReport {
        cache_dir: cache_dir.to_path_buf(),
        capabilities: *capabilities,
        strategy,
        entry_count: entries.len(),
        total_bytes: entries.iter().map(|entry| entry.size).sum(),
        warnings,
    }
}
