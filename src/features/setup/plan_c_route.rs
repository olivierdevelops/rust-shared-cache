use crate::domain::{is_own_program, is_stand_in, CRoute, CRouteDecision};
use std::path::Path;

// vhco:usecase setup.plan_c_route(current: CRoute, cc: PathBuf, cxx: PathBuf, wanted: bool, force: bool) -> CRouteDecision
// vhco:label Decide how enable routes C
// vhco:about Decides which `[env]` entries `cargo shared-cache enable` writes so that build scripts' C compiles reach the cache: all that differ with `--c`, only moved stand-in paths without it, and never another value unless forced (PROP-2026-0022 C-02).
// vhco:example wanted=false => "Unchanged"
pub fn plan_c_route(
    current: &CRoute,
    cc: &Path,
    cxx: &Path,
    wanted: bool,
    force: bool,
) -> CRouteDecision {
    // vhco:todo never-replace-a-foreign-entry -- a HOST_CC, HOST_CXX or RUST_CACHE_C with another value is the user's choice; without --force the first one found is reported and nothing is written
    // vhco:todo plain-enable-only-moves -- without --c nothing is turned on; an entry that already names a stand-in of this tool in another directory is pointed at the current install, so an upgrade leaves no dead path
    // vhco:todo write-only-what-differs -- the decision lists exactly the entries to write, so a second run writes nothing and an entry of the user's next to ours is kept
    let rows = [
        ("HOST_CC", &current.host_cc, cc.to_string_lossy()),
        ("HOST_CXX", &current.host_cxx, cxx.to_string_lossy()),
        ("RUST_CACHE_C", &current.enabled, "1".into()),
    ];
    let mut entries = Vec::new();
    for (key, previous, target) in rows {
        let target = target.to_string();
        match previous {
            // vhco:step same -- the entry already holds the value => nothing to write for it
            Some(previous) if *previous == target => {}
            // vhco:step moved -- an entry of ours naming another install => write it, with or without --c
            Some(previous) if is_stand_in(previous) => entries.push((key.to_string(), target)),
            _ if !wanted => {}
            // vhco:step absent -- --c and no entry => write it
            None => entries.push((key.to_string(), target)),
            // vhco:step ours-by-hand -- an entry the user routed to this tool by hand => write it
            Some(previous) if force || is_own_program(previous) => {
                entries.push((key.to_string(), target))
            }
            // vhco:error foreign-entry -- another value and no --force => CRouteDecision::Conflict returns
            Some(previous) => {
                return CRouteDecision::Conflict {
                    key: key.to_string(),
                    previous: previous.clone(),
                }
            }
        }
    }
    if entries.is_empty() {
        CRouteDecision::Unchanged
    } else {
        CRouteDecision::Set { entries }
    }
}
