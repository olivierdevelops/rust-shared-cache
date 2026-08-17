use super::ports::LockManager;
use crate::domain::{BuildKey, LockToken};

// vhco:usecase lock.acquire_key_lock(key: BuildKey, attempts: u32) -> LockToken needs LockManager
// vhco:label Acquire a lock for a build key
// vhco:about One writer per build key. Failure to acquire is never fatal: the caller simply compiles without caching.
pub fn acquire_key_lock(key: &BuildKey, attempts: u32, locks: &dyn LockManager) -> LockToken {
    // vhco:todo exclusive-per-key -- take an exclusive lock named by the build key so two concurrent builds cannot write the same entry at once
    for attempt in 0..attempts.max(1) {
        if locks.try_acquire(&key.hex) {
            return LockToken {
                key: key.hex.clone(),
                acquired: true,
            };
        }

        // vhco:todo back-off-between-attempts -- wait before retrying, doubling up to a ceiling. Without this the attempt budget is meaningless: v0.3.2 spun 50 times with no pause, which elapses in microseconds while the write it is waiting for takes hundreds of milliseconds, so a contended lock was reported as unavailable before the holder could plausibly finish
        // vhco:step backoff locks.pause -- 1ms doubling to 100ms, so 50 attempts span seconds rather than microseconds
        let delay = (1u64 << attempt.min(7)).min(100);
        locks.pause(delay);
    }

    // vhco:todo timeout-degrades -- after the configured attempts, give up and report an unacquired token so the caller compiles without caching rather than blocking a developer's build indefinitely
    LockToken {
        key: key.hex.clone(),
        acquired: false,
    }
}
