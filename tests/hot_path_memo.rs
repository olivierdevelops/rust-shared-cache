//! N3 (PLAN-2026-0006 WB3) — hot-path memoization, lock reclaim, GC roots.
//!
//! PLANT: the lock and root tests must fail against `.baseline/`, where a lock
//! file carries no owner and GC pins nothing. The memo tests are regression
//! guards — they assert a memo serves the same identity it recorded, which is
//! the property that keeps an optimization from becoming a wrong key.

mod support;

use rust_shared_cache::domain::{CompilerMemo, GcRoot, LockDecision, LockRecord};
use rust_shared_cache::features::lock::reclaim_stale;
use rust_shared_cache::features::roots::{filter_live_roots, plan_root_registration};

// ---------------------------------------------------------------- lock reclaim

// vhco:test lock.reclaim_stale -- a lock whose owning process is gone must be reclaimable; v0.3.2 wrote a lock file with no owner and never removed it on a kill, so that key became permanently unstorable
#[test]
fn dead_owner_lock_is_reclaimed() {
    let record = LockRecord {
        pid: 424242,
        created_unix_ns: 1_000,
        hostname: "here".into(),
    };
    assert_eq!(
        reclaim_stale(&record, 2_000, 900, &[1, 2, 3], "here"),
        LockDecision::Reclaim,
        "a lock held by a process that no longer exists must not block its key forever"
    );
}

// vhco:test lock.reclaim_stale -- a lock older than its time-to-live is reclaimed even if a live process happens to reuse the recorded pid
#[test]
fn expired_lock_is_reclaimed() {
    let record = LockRecord {
        pid: 7,
        created_unix_ns: 0,
        hostname: "here".into(),
    };
    let ttl_seconds = 900;
    let now = 901 * 1_000_000_000;
    assert_eq!(
        reclaim_stale(&record, now, ttl_seconds, &[7], "here"),
        LockDecision::Reclaim,
        "pid reuse must not make a lock immortal"
    );
}

// vhco:test lock.reclaim_stale -- a lock held by a live process within its time-to-live is respected, so two concurrent builds still serialize their writes
#[test]
fn live_lock_is_respected() {
    let record = LockRecord {
        pid: 7,
        created_unix_ns: 0,
        hostname: "here".into(),
    };
    assert_eq!(
        reclaim_stale(&record, 10 * 1_000_000_000, 900, &[7], "here"),
        LockDecision::Wait,
        "a live owner within the ttl still holds the lock"
    );
}

// vhco:test lock.reclaim_stale -- a lock written by ANOTHER machine (shared cache on a network mount) cannot be judged by local pids, so it is left alone until its ttl expires
#[test]
fn foreign_host_lock_is_not_judged_by_local_pids() {
    let record = LockRecord {
        pid: 7,
        created_unix_ns: 0,
        hostname: "elsewhere".into(),
    };
    assert_eq!(
        reclaim_stale(&record, 10 * 1_000_000_000, 900, &[], "here"),
        LockDecision::Wait,
        "pid 7 being absent HERE says nothing about a process on another host"
    );
}

// ------------------------------------------------------------------- gc roots

// vhco:test roots.plan_root_registration -- a restoring build registers a root naming itself and the entry it is reading
#[test]
fn root_names_its_owner_and_entry() {
    let root = plan_root_registration(99, "abc123", 5);
    assert_eq!(root.pid, 99);
    assert_eq!(root.key, "abc123");
    assert_eq!(root.created_unix_ns, 5);
}

// vhco:test roots.filter_live_roots -- GC must not sweep an entry a live build is restoring; v0.3.2 pinned nothing, so gc could remove an entry between the manifest load and the restore
#[test]
fn live_root_pins_its_entry() {
    let roots = vec![
        GcRoot {
            pid: 11,
            key: "live".into(),
            created_unix_ns: 0,
        },
        GcRoot {
            pid: 12,
            key: "dead".into(),
            created_unix_ns: 0,
        },
    ];
    let pinned = filter_live_roots(&roots, &[11]);
    assert_eq!(
        pinned,
        vec!["live".to_string()],
        "only a root whose owner is still running may pin an entry"
    );
}

// vhco:test roots.filter_live_roots -- a root left behind by a killed build is ignored, so a crash cannot pin an entry permanently
#[test]
fn dead_root_does_not_pin() {
    let roots = vec![GcRoot {
        pid: 999_999,
        key: "orphan".into(),
        created_unix_ns: 0,
    }];
    assert!(
        filter_live_roots(&roots, &[1, 2]).is_empty(),
        "an abandoned root must not keep an entry alive forever"
    );
}

// ---------------------------------------------------------------- memo safety

// vhco:test invocation.compute_key -- a compiler memo is only valid for the exact binary that produced it; a changed mtime or size must invalidate it, because serving a stale identity would produce a wrong key rather than a slow build
#[test]
fn compiler_memo_is_bound_to_the_binary_it_recorded() {
    let memo = CompilerMemo {
        path: "/usr/bin/rustc".into(),
        mtime_ns: 100,
        size: 646_032,
        binary_hash: "aaa".into(),
        version: "rustc 1.96.0".into(),
        host: "x86_64-unknown-linux-gnu".into(),
    };
    assert!(memo.matches(100, 646_032), "same binary — memo applies");
    assert!(
        !memo.matches(101, 646_032),
        "toolchain updated — memo is stale"
    );
    assert!(
        !memo.matches(100, 646_033),
        "different binary — memo is stale"
    );
}
