use crate::domain::{BuildKey, EntryUsage, ReachabilitySet};

// vhco:usecase gc.mark_reachable(entries: Vec<EntryUsage>, pinned: Vec<BuildKey>) -> ReachabilitySet
// vhco:label Mark reachable entries
// vhco:about Determines what collection must not remove, by tracing what exists now rather than by counting references.
pub fn mark_reachable(entries: &[EntryUsage], pinned: &[BuildKey]) -> ReachabilitySet {
    let mut keys: Vec<BuildKey> = Vec::new();

    // vhco:todo trace-not-refcount -- reachability is derived from the entries that exist right now; a build killed midway would leave a maintained reference count permanently wrong and unrepairable without a full scan, so no count is ever kept
    for entry in entries {
        if !keys.contains(&entry.build_key) {
            keys.push(entry.build_key.clone());
        }
    }

    // vhco:todo pin-in-use -- a key a live build has pinned is reachable even if it looks idle, so collection can never delete an entry a running compile is restoring from
    for key in pinned {
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }

    ReachabilitySet { keys }
}
