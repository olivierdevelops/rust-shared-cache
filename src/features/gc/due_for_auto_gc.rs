// vhco:usecase gc.due_for_auto_gc(last_run: Option<i64>, now: i64, disabled: bool) -> bool
// vhco:label Decide whether automatic gc is due
// vhco:about After a store, decides whether the wrapper starts the background gc: never when turned off, always when it has never run, otherwise only when the last start was more than 24 hours ago (PROP-2026-0009 C-04).
// vhco:example last_run=null, now=0, disabled=false => true
pub fn due_for_auto_gc(last_run: Option<i64>, now: i64, disabled: bool) -> bool {
    // vhco:todo at-most-daily -- after a store the wrapper may start gc in the background, but at most once per 24 hours, so a build that stores hundreds of entries starts at most one gc
    // vhco:todo respect-opt-out -- RUST_CACHE_NO_AUTO_GC turns automatic gc off entirely
    // vhco:step disabled -- RUST_CACHE_NO_AUTO_GC is set => false
    if disabled {
        return false;
    }
    // vhco:step interval -- never run, or started more than a day ago => true
    match last_run {
        None => true,
        Some(at) => now - at >= AUTO_GC_INTERVAL_SECS,
    }
}

/// Automatic gc starts at most once per this interval (PROP-2026-0009 R8).
pub const AUTO_GC_INTERVAL_SECS: i64 = 86_400;
