use super::ports::LockManager;
use crate::domain::{BuildKey, LockToken};

// vhco:usecase lock.acquire_key_lock(key: BuildKey, attempts: u32) -> LockToken needs LockManager
// vhco:label Acquire a lock for a build key
// vhco:about One writer per build key. Failure to acquire is never fatal: the caller simply compiles without caching.
pub fn acquire_key_lock(key: &BuildKey, attempts: u32, locks: &dyn LockManager) -> LockToken {
    // vhco:todo exclusive-per-key -- take an exclusive lock named by the build key so two concurrent builds cannot write the same entry at once
    for _ in 0..attempts.max(1) {
        if locks.try_acquire(&key.hex) {
            return LockToken {
                key: key.hex.clone(),
                acquired: true,
            };
        }
    }

    // vhco:todo timeout-degrades -- after the configured attempts, give up and report an unacquired token so the caller compiles without caching rather than blocking a developer's build indefinitely
    LockToken {
        key: key.hex.clone(),
        acquired: false,
    }
}
