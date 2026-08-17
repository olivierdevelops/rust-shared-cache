use crate::domain::{EntryUsage, EvictionPlan, ReachabilitySet};

// vhco:usecase gc.plan_eviction(entries: Vec<EntryUsage>, reachable: ReachabilitySet, max_bytes: u64, max_age_seconds: i64, now: i64, dry_run: bool) -> EvictionPlan
// vhco:label Plan which entries to evict
// vhco:about Decides exactly what to remove to bring the cache under its size and age limits, discarding as little as possible.
pub fn plan_eviction(
    entries: &[EntryUsage],
    reachable: &ReachabilitySet,
    max_bytes: u64,
    max_age_seconds: i64,
    now: i64,
    dry_run: bool,
) -> EvictionPlan {
    let mut evict = Vec::new();
    let mut freed = 0u64;
    let mut live: Vec<&EntryUsage> = Vec::new();

    // vhco:todo evict-unreachable-first -- an unreachable entry costs space and can never produce a hit, so it goes before anything reachable is considered
    for entry in entries {
        if reachable.contains(&entry.build_key) {
            live.push(entry);
        } else {
            evict.push(entry.build_key.clone());
            freed += entry.size;
        }
    }

    // vhco:todo evict-by-age -- an entry unused for longer than the age limit is unlikely to be worth its space, so it goes next
    if max_age_seconds > 0 {
        live.retain(|entry| {
            if now.saturating_sub(entry.last_used) > max_age_seconds {
                evict.push(entry.build_key.clone());
                freed += entry.size;
                false
            } else {
                true
            }
        });
    }

    // vhco:todo evict-lru-until-under-cap -- evict least-recently-used entries until the total fits the cap, so the cache stays bounded however much is built
    if max_bytes > 0 {
        let mut total: u64 = live.iter().map(|entry| entry.size).sum();
        // Oldest first, so the least useful entry is always the next candidate.
        live.sort_by_key(|entry| entry.last_used);
        for entry in &live {
            // vhco:todo never-exceed-need -- stop the moment the cap is met, so no entry is discarded that did not have to be
            if total <= max_bytes {
                break;
            }
            evict.push(entry.build_key.clone());
            freed += entry.size;
            total = total.saturating_sub(entry.size);
        }
    }

    // vhco:todo dry-run-is-inert -- produce the identical plan but mark it, so the caller deletes nothing; a dry run a user cannot trust is worse than no dry run at all
    EvictionPlan {
        evict,
        freed_bytes: freed,
        dry_run,
    }
}
