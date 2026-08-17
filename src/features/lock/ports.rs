// vhco:port LockManager { try_acquire(String) -> bool; release(String); pause(u64) }
// vhco:about Exclusive access to one build key while it is being written. `pause` is a port rather than a sleep inside the use case, because waiting is an effect and a use case that slept would no longer be pure or testable at speed.
pub trait LockManager {
    fn try_acquire(&self, key: &str) -> bool;
    fn release(&self, key: &str);

    /// Wait before the next attempt. A test implementation records the delay
    /// instead of spending it.
    fn pause(&self, millis: u64);
}
