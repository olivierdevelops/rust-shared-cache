use crate::domain::GcRoot;

// vhco:port RootRegistry { list() -> Vec<GcRoot>; register(GcRoot) -> bool; unregister(GcRoot) -> bool }
// vhco:about Where declared GC roots live. Reading them is how collection learns which entries a running build is mid-restore on.
pub trait RootRegistry {
    fn list(&self) -> Vec<GcRoot>;
    fn register(&self, root: &GcRoot) -> bool;
    fn unregister(&self, root: &GcRoot) -> bool;
}

// vhco:port ProcessLiveness { live_pids() -> Vec<u32>; is_alive(u32) -> bool }
// vhco:about Which processes still exist. A root or lock owned by a process that has exited is abandoned, and this is how that is discovered.
pub trait ProcessLiveness {
    fn is_alive(&self, pid: u32) -> bool;
    fn live_pids(&self) -> Vec<u32>;
}
