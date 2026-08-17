use crate::domain::{BuildKey, EntryUsage};

// vhco:port EntryEnumerator { entries() -> Vec<EntryUsage>; remove(BuildKey) -> bool }
// vhco:about Reads what the cache currently holds and removes entries an eviction plan names.
pub trait EntryEnumerator {
    fn entries(&self) -> Vec<EntryUsage>;
    fn remove(&self, key: &BuildKey) -> bool;
}
