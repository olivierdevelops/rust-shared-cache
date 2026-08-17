mod support;

use rust_shared_cache::domain::BuildKey;
use rust_shared_cache::features::lock::{acquire_key_lock, LockManager};
use rust_shared_cache::infra::FileLockManager;
use support::CountingLocks;

// vhco:test lock.acquire_key_lock -- an available lock is acquired
#[test]
fn lock_is_acquired_when_free() {
    let locks = CountingLocks::new(1);
    let token = acquire_key_lock(&BuildKey::new("k"), 5, &locks);
    assert!(token.acquired);
}

// vhco:test lock.acquire_key_lock -- when the lock cannot be taken the caller gets an unacquired token and builds without caching, rather than blocking
#[test]
fn lock_failure_degrades_rather_than_blocking() {
    let locks = CountingLocks::new(0);
    let token = acquire_key_lock(&BuildKey::new("k"), 5, &locks);
    assert!(!token.acquired, "must give up rather than wait forever");
    assert_eq!(token.key, "k");
}

// vhco:test lock.acquire_key_lock -- at least one attempt is always made, even if zero attempts are requested
#[test]
fn at_least_one_attempt_is_made() {
    let locks = CountingLocks::new(1);
    assert!(acquire_key_lock(&BuildKey::new("k"), 0, &locks).acquired);
}

// vhco:test lock.acquire_key_lock -- the real file lock is exclusive: a second holder cannot take it until the first releases
#[test]
fn file_lock_is_exclusive() {
    let dir = tempfile::tempdir().unwrap();
    let locks = FileLockManager::new(dir.path());

    assert!(locks.try_acquire("key-one"));
    assert!(!locks.try_acquire("key-one"), "already held");
    assert!(
        locks.try_acquire("key-two"),
        "a different key is independent"
    );

    locks.release("key-one");
    assert!(locks.try_acquire("key-one"), "available after release");
}

// vhco:test lock.acquire_key_lock -- concurrent contenders produce exactly one winner
#[test]
fn only_one_contender_wins() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();

    let winners: usize = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..16)
            .map(|_| {
                let root = root.clone();
                scope.spawn(move || {
                    let locks = FileLockManager::new(&root);
                    usize::from(acquire_key_lock(&BuildKey::new("contended"), 1, &locks).acquired)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });

    assert_eq!(winners, 1, "exactly one writer may hold a build key");
}

// vhco:test lock.acquire_key_lock -- a lock file is never observable EMPTY. An empty body is how an abandoned lock is recognised, so a lock published in two steps (create, then write) lets a racing contender read the gap, judge the lock abandoned, and take a key its owner already holds. Publishing atomically is what makes the reclaim rule safe.
#[test]
fn a_held_lock_always_carries_its_owner() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let locks = FileLockManager::new(&root);
    assert!(acquire_key_lock(&BuildKey::new("owned"), 1, &locks).acquired);

    let body = std::fs::read_to_string(root.join("locks/owned.lock")).expect("lock file exists");
    assert!(
        !body.trim().is_empty(),
        "a held lock must name its owner; an empty one reads as abandoned"
    );
    assert!(
        body.contains("\"pid\""),
        "the owner record must be complete, got: {body}"
    );
}

// vhco:test lock.reclaim_stale -- a lock left by a process that no longer exists is reclaimable, so one killed build cannot make a key permanently unstorable. v0.3.2 wrote an ownerless lock and never recovered from this.
#[test]
fn an_abandoned_lock_is_reclaimed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(root.join("locks")).unwrap();
    // A lock owned by a pid that cannot be running, as a killed build leaves.
    std::fs::write(
        root.join("locks/stale.lock"),
        r#"{"pid":4294967294,"created_unix_ns":0,"hostname":"unknown"}"#,
    )
    .unwrap();

    let locks = FileLockManager::new(&root);
    assert!(
        acquire_key_lock(&BuildKey::new("stale"), 1, &locks).acquired,
        "a lock whose owner is gone must not block its key forever"
    );
}
