// vhco:port LockManager { try_acquire(String) -> bool; release(String) }
// vhco:about Exclusive access to one build key while it is being written.
pub trait LockManager {
    fn try_acquire(&self, key: &str) -> bool;
    fn release(&self, key: &str);
}
