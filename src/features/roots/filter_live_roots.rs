use crate::domain::GcRoot;

// vhco:usecase roots.filter_live_roots(roots: Vec<GcRoot>, live_pids: Vec<u32>) -> Vec<String>
// vhco:label Keep the roots that still have an owner
// vhco:about Reduces the declared roots to the entry keys collection must spare. A root whose owner has exited is ignored, so a crashed build cannot pin an entry permanently.
// vhco:example roots=[{pid:11,key:"live"},{pid:12,key:"dead"}] live_pids=[11] => ["live"]
pub fn filter_live_roots(roots: &[GcRoot], live_pids: &[u32]) -> Vec<String> {
    // vhco:todo honour-only-live-owners -- a root is a promise that some process is mid-restore. When that process is gone the promise is void, and honouring it anyway would be a refcount that never decrements: an entry pinned by a build that died is an entry the cache can never reclaim
    // vhco:step filter live_pids.contains -- drop every root whose owner has exited; those files are swept separately
    // vhco:step collect map -- the surviving keys are exactly what collection must not remove
    roots
        .iter()
        .filter(|root| live_pids.contains(&root.pid))
        .map(|root| root.key.clone())
        .collect()
}
