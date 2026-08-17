mod support;

use rust_shared_cache::domain::{BuildKey, EntryUsage, FsCapabilities, Strategy};
use rust_shared_cache::features::doctor::diagnose_cache;
use rust_shared_cache::features::gc::{mark_reachable, plan_eviction};
use std::path::Path;

fn entry(key: &str, size: u64, last_used: i64) -> EntryUsage {
    EntryUsage {
        build_key: BuildKey::new(key),
        size,
        last_used,
    }
}

const NO_LIMIT: u64 = 0;
const NO_AGE: i64 = 0;

// vhco:test gc.mark_reachable -- everything currently present is reachable; reachability is traced, never refcounted
#[test]
fn present_entries_are_reachable() {
    let entries = vec![entry("a", 10, 0), entry("b", 20, 0)];
    let set = mark_reachable(&entries, &[]);
    assert!(set.contains(&BuildKey::new("a")));
    assert!(set.contains(&BuildKey::new("b")));
}

// vhco:test gc.mark_reachable -- a key a live build pinned is reachable even though no entry lists it, so collection cannot delete what a running compile is restoring
#[test]
fn pinned_keys_are_reachable() {
    let set = mark_reachable(&[], &[BuildKey::new("in-use")]);
    assert!(set.contains(&BuildKey::new("in-use")));
}

// vhco:test gc.plan_eviction -- with no limits set, nothing reachable is evicted
#[test]
fn no_limits_evicts_nothing() {
    let entries = vec![entry("a", 10, 100), entry("b", 20, 200)];
    let reachable = mark_reachable(&entries, &[]);
    let plan = plan_eviction(&entries, &reachable, &[], NO_LIMIT, NO_AGE, 1_000, false);
    assert!(plan.evict.is_empty());
    assert_eq!(plan.freed_bytes, 0);
}

// vhco:test gc.plan_eviction -- unreachable entries go first, since they cost space and can never produce a hit
#[test]
fn unreachable_entries_are_evicted_first() {
    let entries = vec![entry("a", 10, 100), entry("orphan", 50, 100)];
    // Only `a` is reachable.
    let reachable = mark_reachable(&[entry("a", 10, 100)], &[]);
    let plan = plan_eviction(&entries, &reachable, &[], NO_LIMIT, NO_AGE, 1_000, false);
    assert_eq!(plan.evict, vec![BuildKey::new("orphan")]);
    assert_eq!(plan.freed_bytes, 50);
}

// vhco:test gc.plan_eviction -- entries unused beyond the age limit are evicted
#[test]
fn old_entries_are_evicted() {
    let entries = vec![entry("fresh", 10, 900), entry("stale", 20, 100)];
    let reachable = mark_reachable(&entries, &[]);
    let plan = plan_eviction(&entries, &reachable, &[], NO_LIMIT, 500, 1_000, false);
    assert_eq!(plan.evict, vec![BuildKey::new("stale")]);
}

// vhco:test gc.plan_eviction -- least-recently-used entries are evicted until the cache fits its cap
#[test]
fn lru_evicts_until_under_the_cap() {
    let entries = vec![
        entry("oldest", 100, 1),
        entry("middle", 100, 2),
        entry("newest", 100, 3),
    ];
    let reachable = mark_reachable(&entries, &[]);
    // Cap of 250 requires shedding one 100-byte entry.
    let plan = plan_eviction(&entries, &reachable, &[], 250, NO_AGE, 1_000, false);
    assert_eq!(plan.evict, vec![BuildKey::new("oldest")]);
    assert_eq!(plan.freed_bytes, 100);
}

// vhco:test gc.plan_eviction -- eviction stops as soon as the cap is met, so nothing is discarded that did not have to be
#[test]
fn eviction_stops_once_under_the_cap() {
    let entries = vec![entry("a", 100, 1), entry("b", 100, 2), entry("c", 100, 3)];
    let reachable = mark_reachable(&entries, &[]);
    let plan = plan_eviction(&entries, &reachable, &[], 100, NO_AGE, 1_000, false);
    assert_eq!(plan.evict.len(), 2, "exactly enough, not everything");
}

// vhco:test gc.plan_eviction -- a dry run produces the identical plan but is marked so nothing is deleted
#[test]
fn dry_run_produces_the_same_plan_but_is_marked() {
    let entries = vec![entry("oldest", 100, 1), entry("newest", 100, 3)];
    let reachable = mark_reachable(&entries, &[]);
    let live = plan_eviction(&entries, &reachable, &[], 100, NO_AGE, 1_000, false);
    let dry = plan_eviction(&entries, &reachable, &[], 100, NO_AGE, 1_000, true);
    assert_eq!(live.evict, dry.evict);
    assert_eq!(live.freed_bytes, dry.freed_bytes);
    assert!(dry.dry_run);
    assert!(!live.dry_run);
}

// vhco:test gc.plan_eviction -- a pinned key survives collection even when it is the least recently used
#[test]
fn pinned_entry_is_not_evicted_as_unreachable() {
    let entries = vec![entry("pinned", 100, 1)];
    let reachable = mark_reachable(&[], &[BuildKey::new("pinned")]);
    let plan = plan_eviction(&entries, &reachable, &[], NO_LIMIT, NO_AGE, 1_000, false);
    assert!(plan.evict.is_empty(), "a live build's entry must survive");
}

// vhco:test doctor.diagnose_cache -- the probed capabilities and chosen strategy are always reported
#[test]
fn doctor_reports_capabilities_and_usage() {
    let entries = vec![entry("a", 100, 0), entry("b", 200, 0)];
    let report = diagnose_cache(
        Path::new("/cache"),
        &FsCapabilities {
            same_device: true,
            hardlink: true,
            reflink: false,
        },
        Strategy::Hardlink,
        &entries,
    );
    assert_eq!(report.entry_count, 2);
    assert_eq!(report.total_bytes, 300);
    assert_eq!(report.strategy, Strategy::Hardlink);
}

// vhco:test doctor.diagnose_cache -- when hard links are used the user is warned that artifacts are read-only, which is the failure they would otherwise hit blind
#[test]
fn doctor_warns_about_readonly_hardlinks() {
    let report = diagnose_cache(
        Path::new("/cache"),
        &FsCapabilities {
            same_device: true,
            hardlink: true,
            reflink: false,
        },
        Strategy::Hardlink,
        &[],
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("permission error")),
        "the read-only hard link consequence must be stated: {:?}",
        report.warnings
    );
}

// vhco:test doctor.diagnose_cache -- a cross-device cache is reported, since it explains why no disk saving appears
#[test]
fn doctor_warns_when_devices_differ() {
    let report = diagnose_cache(
        Path::new("/cache"),
        &FsCapabilities {
            same_device: false,
            hardlink: false,
            reflink: false,
        },
        Strategy::Copy,
        &[],
    );
    assert!(report
        .warnings
        .iter()
        .any(|w| w.contains("different devices")));
}

// vhco:test gc.plan_eviction -- an entry a live build has pinned survives the SIZE pass, not merely the unreachable sweep. Marking it reachable is not enough: reachability only guards the first pass, so an entry being restored could still be evicted by LRU and vanish out from under the build reading it.
#[test]
fn a_pinned_entry_survives_the_size_cap() {
    let entries = vec![entry("pinned", 1_000, 0), entry("cold", 1_000, 0)];
    let pinned = vec![BuildKey::new("pinned")];
    let reachable = mark_reachable(&entries, &pinned);

    // A cap far below the total forces the LRU pass to evict something.
    let plan = plan_eviction(&entries, &reachable, &pinned, 1, NO_AGE, 1_000, false);

    assert!(
        !plan.evict.contains(&BuildKey::new("pinned")),
        "a live build's entry must never be evicted, even to meet the cap"
    );
    assert!(
        plan.evict.contains(&BuildKey::new("cold")),
        "unpinned entries are still evicted to make room"
    );
}

// vhco:test gc.plan_eviction -- a pinned entry still counts toward the total, so the cap is computed against the cache that actually exists rather than a smaller one
#[test]
fn a_pinned_entry_still_counts_toward_the_cap() {
    let entries = vec![entry("pinned", 1_000, 0), entry("cold", 10, 0)];
    let pinned = vec![BuildKey::new("pinned")];
    let reachable = mark_reachable(&entries, &pinned);

    // The pinned entry alone exceeds the cap, so the only evictable entry goes.
    let plan = plan_eviction(&entries, &reachable, &pinned, 500, NO_AGE, 1_000, false);
    assert!(
        plan.evict.contains(&BuildKey::new("cold")),
        "ignoring pinned bytes would under-count the cache and evict too little"
    );
}
