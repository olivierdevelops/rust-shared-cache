use super::anchor_closure::{join_relative, token};
use crate::domain::SourceClosure;
use std::path::Path;

// vhco:usecase closure.resolve_closure(recorded: SourceClosure, target: Option<PathBuf>) -> Option<SourceClosure>
// vhco:label Resolve anchored members against this project's target
// vhco:about The other half of anchor_closure: a saved record is turned back into THIS project's paths before anything is digested, so a project never keys on, or reports to Cargo, another project's generated files (INC-2026-0005).
// vhco:example recorded={"paths":["/__rust_cache_target__/debug/build/x-1/out/gen.rs"]} target="/q/target" => {"paths":["/q/target/debug/build/x-1/out/gen.rs"]}
pub fn resolve_closure(recorded: SourceClosure, target: Option<&Path>) -> Option<SourceClosure> {
    let mut paths = Vec::with_capacity(recorded.paths.len());
    for member in recorded.paths {
        match member.strip_prefix(token()) {
            // vhco:todo resolve-token-members -- each member starting with the token is rewritten to the CURRENT target directory joined with its remainder, so a project only digests its own generated files; order is kept
            Ok(relative) => {
                // vhco:todo token-without-target-is-stale -- a record with a token member and no owned target directory cannot be resolved; None makes the caller compile and re-record
                // vhco:error unresolvable-member -- a token member and no target => None returns
                let target = target?;
                paths.push(join_relative(target, relative));
            }
            Err(_) => paths.push(member),
        }
    }
    Some(SourceClosure { paths, ..recorded })
}
