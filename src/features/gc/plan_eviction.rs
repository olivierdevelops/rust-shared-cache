use crate::domain::{BuildKey, EntryUsage, EvictionPlan, ReachabilitySet};

// vhco:usecase gc.plan_eviction(entries: Vec<EntryUsage>, reachable: ReachabilitySet, pinned: Vec<BuildKey>, max_bytes: u64, max_age_seconds: i64, now: i64, dry_run: bool) -> EvictionPlan
// vhco:label Plan which entries to evict
// vhco:about Decides exactly what to remove to bring the cache under its size and age limits, discarding as little as possible — and never an entry a running build is reading.
pub fn plan_eviction(
    entries: &[EntryUsage],
    reachable: &ReachabilitySet,
    pinned: &[BuildKey],
    max_bytes: u64,
    max_age_seconds: i64,
    now: i64,
    dry_run: bool,
) -> EvictionPlan {
    let mut evict = Vec::new();
    // `freed` is what the cache stops holding; `reclaimed` is what the disk
    // regains. They differ because an entry file still hard-linked from a
    // project's `target/` stays on disk when the cache unlinks it.
    let mut freed = 0u64;
    let mut reclaimed = 0u64;
    let mut live: Vec<&EntryUsage> = Vec::new();

    // vhco:todo spare-pinned-entries-in-every-pass -- an entry a running build has declared it is restoring must survive age and size eviction too, not merely the unreachable sweep. Marking it "reachable" is not enough: reachability only protects against the first pass, so a pinned entry could still be evicted by the LRU pass and vanish mid-restore. Pinned keys are therefore held out of the candidate set entirely
    let is_pinned = |key: &BuildKey| pinned.contains(key);

    // vhco:todo evict-unreachable-first -- an unreachable entry costs space and can never produce a hit, so it goes before anything reachable is considered
    for entry in entries {
        if is_pinned(&entry.build_key) {
            // Not even a candidate: a live reader owns it.
            continue;
        }
        if reachable.contains(&entry.build_key) {
            live.push(entry);
        } else {
            evict.push(entry.build_key.clone());
            freed += entry.size;
            reclaimed += entry.reclaimable_bytes;
        }
    }

    // vhco:todo evict-by-age -- an entry unused for longer than the age limit is unlikely to be worth its space, so it goes next
    if max_age_seconds > 0 {
        live.retain(|entry| {
            if now.saturating_sub(entry.last_used) > max_age_seconds {
                evict.push(entry.build_key.clone());
                freed += entry.size;
                reclaimed += entry.reclaimable_bytes;
                false
            } else {
                true
            }
        });
    }

    // vhco:todo evict-lru-until-under-cap -- evict least-recently-used entries until the total fits the cap, so the cache stays bounded however much is built
    // vhco:todo cap-on-reclaimable -- the cap bounds the bytes held ONLY by the cache, because an entry file also hard-linked from a project's target/ stays on disk when the cache unlinks it. Counting those bytes would make the cap unreachable and report space as freed that the disk never regained
    if max_bytes > 0 {
        // Pinned entries still occupy space, so they count toward the total even
        // though they cannot be evicted. Otherwise the cap would be computed
        // against a smaller cache than exists and evict too little.
        let pinned_bytes: u64 = entries
            .iter()
            .filter(|entry| is_pinned(&entry.build_key))
            .map(|entry| entry.reclaimable_bytes)
            .sum();
        let mut total: u64 = live
            .iter()
            .map(|entry| entry.reclaimable_bytes)
            .sum::<u64>()
            + pinned_bytes;
        // Oldest first, so the least useful entry is always the next candidate.
        live.sort_by_key(|entry| entry.last_used);
        for entry in &live {
            // vhco:todo never-exceed-need -- stop the moment the cap is met, so no entry is discarded that did not have to be
            if total <= max_bytes {
                break;
            }
            // vhco:todo skip-zero-reclaimable -- evicting an entry whose files are all still linked from a project returns no bytes, so it is never chosen by the size pass: the cache would lose a hit for nothing
            if entry.reclaimable_bytes == 0 {
                continue;
            }
            evict.push(entry.build_key.clone());
            freed += entry.size;
            reclaimed += entry.reclaimable_bytes;
            total = total.saturating_sub(entry.reclaimable_bytes);
        }
    }

    // vhco:todo dry-run-is-inert -- produce the identical plan but mark it, so the caller deletes nothing; a dry run a user cannot trust is worse than no dry run at all
    EvictionPlan {
        evict,
        freed_bytes: freed,
        reclaimed_bytes: reclaimed,
        dry_run,
    }
}
