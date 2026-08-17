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
