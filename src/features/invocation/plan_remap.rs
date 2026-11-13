use crate::domain::{RemapInput, RemapPlan, RemapRule, RemapStatus};
use std::path::Path;

// vhco:usecase invocation.plan_remap(input: RemapInput) -> RemapPlan
// vhco:label Decide whether to remap the target directory
// vhco:about Decides whether to add a `--remap-path-prefix` that maps the Cargo target directory onto a fixed destination, so a dependency compiled in one project produces the same bytes as in any other. Only cacheable compilations are touched; anything uncertain adds nothing.
pub fn plan_remap(input: &RemapInput) -> RemapPlan {
    // vhco:todo respect-opt-out -- RUST_CACHE_NO_AUTO_REMAP restores per-project keys exactly as before, for users who need real paths in dependency debuginfo
    if input.disabled {
        return RemapPlan::none(RemapStatus::Disabled);
    }

    // vhco:todo respect-caller-remap -- a remap the caller supplied is theirs: adding a second set could contradict it, and the key already normalizes to the destinations the caller chose
    if input.caller_remapped {
        return RemapPlan::none(RemapStatus::CallerSupplied);
    }

    // vhco:todo only-cacheable -- a workspace crate or a probe is never cached, so changing its debuginfo would cost the user real paths for nothing
    if !input.cacheable {
        return RemapPlan::none(RemapStatus::NotApplicable);
    }

    // vhco:todo target-rule -- the only project-specific path a dependency compile sees is the target directory (--out-dir and -L point into it; the working directory is the dependency's own source directory, which is the same in every project). Mapping that one prefix is what makes the artifacts identical across projects: measured, 56 of 56 dependency artifacts byte-identical between two project locations
    // vhco:todo unavailable-means-no-injection -- without a target directory that actually contains the output directory, a remap could cover the wrong prefix, so none is added and the compilation keeps its per-project key
    let (Some(out_dir), Some(target_dir)) = (&input.out_dir, &input.target_dir) else {
        return RemapPlan::none(RemapStatus::Unavailable);
    };
    if !Path::new(out_dir).starts_with(target_dir) {
        return RemapPlan::none(RemapStatus::Unavailable);
    }

    RemapPlan {
        status: RemapStatus::Injected,
        rules: vec![RemapRule {
            from: target_dir.clone(),
            to: RemapPlan::TARGET_DESTINATION.to_string(),
        }],
    }
}
