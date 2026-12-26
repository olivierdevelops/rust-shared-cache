use crate::domain::{is_own_program, CRoute};

// vhco:usecase setup.plan_c_unroute(current: CRoute) -> Vec<String>
// vhco:label Decide which C routing entries disable removes
// vhco:about Names the `[env]` entries of the user's Cargo config that `cargo shared-cache disable` removes: only this tool's own (PROP-2026-0022 C-03).
// vhco:example current=empty => []
pub fn plan_c_unroute(current: &CRoute) -> Vec<String> {
    // vhco:todo remove-only-own-entries -- HOST_CC and HOST_CXX are removed only when they name this tool; RUST_CACHE_C only when it is 1 and one of those two is ours, because alone it is a setting the user made
    let ours = |value: &Option<String>| value.as_deref().is_some_and(is_own_program);
    let mut keys = Vec::new();
    // vhco:step compilers -- each compiler entry that names this tool => removed
    for (key, value) in [
        ("HOST_CC", &current.host_cc),
        ("HOST_CXX", &current.host_cxx),
    ] {
        if ours(value) {
            keys.push(key.to_string());
        }
    }
    // vhco:step switch -- RUST_CACHE_C = "1" next to one of them => removed with it
    if !keys.is_empty() && current.enabled.as_deref() == Some("1") {
        keys.push("RUST_CACHE_C".to_string());
    }
    keys
}
