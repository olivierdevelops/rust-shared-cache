mod support;

use rust_shared_cache::domain::{
    BuildKey, EntryUsage, FsCapabilities, PolicyOverrides, PolicyResolution, Strategy,
};
use rust_shared_cache::features::cache::resolve_policy;
use rust_shared_cache::features::doctor::diagnose_cache;
use rust_shared_cache::features::gc::{mark_reachable, plan_eviction};
use std::path::Path;

fn entry(key: &str, size: u64, last_used: i64) -> EntryUsage {
    EntryUsage {
        build_key: BuildKey::new(key),
        size,
        // Unshared by default: every byte of the entry is returned by evicting it.
        reclaimable_bytes: size,
        last_used,
    }
}

fn no_remap() -> rust_shared_cache::domain::RemapPlan {
    rust_shared_cache::domain::RemapPlan::none(
        rust_shared_cache::domain::RemapStatus::NotApplicable,
    )
}

fn default_policy() -> PolicyResolution {
    resolve_policy(&PolicyOverrides::default())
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
            clonefile: false,
        },
        Strategy::Hardlink,
        &entries,
        &default_policy(),
        &no_remap(),
    );
    assert_eq!(report.entry_count, 2);
    assert_eq!(report.total_bytes, 300);
    assert_eq!(report.strategy, Strategy::Hardlink);
}

// vhco:test doctor.diagnose_cache -- when hard links are used the user is told artifacts share an inode with the cache, that restore re-checks digests, and how to opt out; the old warning claimed the objects were read-only, which was never true
#[test]
fn doctor_warns_about_shared_inodes() {
    let report = diagnose_cache(
        Path::new("/cache"),
        &FsCapabilities {
            same_device: true,
            hardlink: true,
            reflink: false,
            clonefile: false,
        },
        Strategy::Hardlink,
        &[],
        &default_policy(),
        &no_remap(),
    );
    let warning = report
        .warnings
        .iter()
        .find(|w| w.contains("share an inode"))
        .unwrap_or_else(|| {
            panic!(
                "the shared-inode consequence must be stated: {:?}",
                report.warnings
            )
        });
    assert!(
        warning.contains("digest"),
        "must say changes are detected: {warning}"
    );
    assert!(
        warning.contains("RUST_CACHE_MATERIALIZE=copy"),
        "must name the opt-out: {warning}"
    );
    assert!(
        !report.warnings.iter().any(|w| w.contains("read-only")),
        "cache objects are not read-only and no warning may say so: {:?}",
        report.warnings
    );
}

// vhco:test doctor.diagnose_cache -- the report separates the cache's apparent size from the bytes held only by the cache, because gc's cap applies to the second
#[test]
fn doctor_reports_reclaimable_bytes() {
    let mut linked = entry("linked", 1_000, 0);
    linked.reclaimable_bytes = 100;
    let entries = vec![linked, entry("solo", 50, 0)];
    let report = diagnose_cache(
        Path::new("/cache"),
        &FsCapabilities::none(),
        Strategy::Copy,
        &entries,
        &default_policy(),
        &no_remap(),
    );
    assert_eq!(report.total_bytes, 1_050);
    assert_eq!(report.reclaimable_bytes, 150);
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
            clonefile: false,
        },
        Strategy::Copy,
        &[],
        &default_policy(),
        &no_remap(),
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

fn linked_entry(key: &str, size: u64, reclaimable: u64, last_used: i64) -> EntryUsage {
    EntryUsage {
        build_key: BuildKey::new(key),
        size,
        reclaimable_bytes: reclaimable,
        last_used,
    }
}

// vhco:test gc.plan_eviction -- the size cap bounds the bytes held only by the cache: an entry whose files are all still linked from a project frees nothing, so counting it would make the cap unreachable
#[test]
fn cap_is_measured_on_reclaimable_bytes() {
    // 10_000 apparent, but only 600 would come back. A cap of 1_000 is already met.
    let entries = vec![
        linked_entry("a", 5_000, 300, 1),
        linked_entry("b", 5_000, 300, 2),
    ];
    let reachable = mark_reachable(&entries, &[]);
    let plan = plan_eviction(&entries, &reachable, &[], 1_000, NO_AGE, 1_000, false);
    assert!(
        plan.evict.is_empty(),
        "cap met on reclaimable bytes: {:?}",
        plan.evict
    );
    assert_eq!(plan.reclaimed_bytes, 0);
}

// vhco:test gc.plan_eviction -- the size pass never chooses an entry that returns no bytes, because the cache would lose a hit for nothing
#[test]
fn zero_reclaimable_entries_are_skipped_by_the_size_pass() {
    let entries = vec![
        linked_entry("all-linked", 9_000, 0, 1), // oldest, but frees nothing
        linked_entry("solo", 2_000, 2_000, 2),
    ];
    let reachable = mark_reachable(&entries, &[]);
    let plan = plan_eviction(&entries, &reachable, &[], 1, NO_AGE, 1_000, false);
    assert_eq!(plan.evict, vec![BuildKey::new("solo")]);
}

// vhco:test gc.plan_eviction -- the plan reports bytes the cache stops holding and bytes the disk regains separately, and a dry run reports the same numbers
#[test]
fn plan_reports_apparent_and_reclaimed_bytes() {
    let entries = vec![linked_entry("a", 5_000, 1_200, 1)];
    let reachable = mark_reachable(&[], &[]); // nothing reachable: evicted as unreachable
    let real = plan_eviction(&entries, &reachable, &[], NO_LIMIT, NO_AGE, 1_000, false);
    let dry = plan_eviction(&entries, &reachable, &[], NO_LIMIT, NO_AGE, 1_000, true);
    assert_eq!(real.freed_bytes, 5_000);
    assert_eq!(real.reclaimed_bytes, 1_200);
    assert_eq!((dry.freed_bytes, dry.reclaimed_bytes), (5_000, 1_200));
    assert!(dry.dry_run && !real.dry_run);
}

// vhco:test gc.plan_eviction -- a pinned entry's reclaimable bytes still count toward the cap
#[test]
fn pinned_reclaimable_bytes_count_toward_the_cap() {
    let entries = vec![
        linked_entry("pinned", 1_000, 1_000, 0),
        linked_entry("cold", 500, 500, 1),
    ];
    let pinned = vec![BuildKey::new("pinned")];
    let reachable = mark_reachable(&entries, &pinned);
    let plan = plan_eviction(&entries, &reachable, &pinned, 1_200, NO_AGE, 1_000, false);
    assert_eq!(plan.evict, vec![BuildKey::new("cold")]);
}

// vhco:test gc.plan_eviction -- the entry store accounts in allocated blocks and counts as reclaimable only files with a single hard link, so a file also linked from a project is not promised back to the disk
#[test]
fn entry_store_separates_linked_from_unshared_bytes() {
    use rust_shared_cache::features::gc::EntryEnumerator;
    use rust_shared_cache::infra::FsEntryStore;

    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("invocations/ab/abcdef0123456789/files");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(
        dir.path()
            .join("invocations/ab/abcdef0123456789/manifest.json"),
        "{}",
    )
    .unwrap();
    std::fs::write(files.join("linked.rlib"), vec![7u8; 64 * 1024]).unwrap();
    std::fs::write(files.join("solo.rmeta"), vec![9u8; 32 * 1024]).unwrap();
    // A project's target/ also links the first file.
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::hard_link(files.join("linked.rlib"), project.join("linked.rlib")).unwrap();

    let entries = FsEntryStore::new(dir.path().to_path_buf()).entries();
    assert_eq!(entries.len(), 1);
    let usage = &entries[0];

    let blocks = |p: &std::path::Path| facts(p).allocated;
    let linked = blocks(&files.join("linked.rlib"));
    let solo = blocks(&files.join("solo.rmeta"));
    let manifest = blocks(
        &dir.path()
            .join("invocations/ab/abcdef0123456789/manifest.json"),
    );
    assert_eq!(
        usage.size,
        linked + solo + manifest,
        "size is allocated blocks of every file"
    );
    assert_eq!(
        usage.reclaimable_bytes,
        solo + manifest,
        "the linked file stays on disk when the entry is removed"
    );
}

/// File facts through the platform layer, so link and identity checks run on every platform.
fn facts(path: impl AsRef<std::path::Path>) -> rust_shared_cache::infra::platform::FileFacts {
    let path = path.as_ref();
    rust_shared_cache::infra::platform::file_facts(path, &std::fs::metadata(path).unwrap())
}
