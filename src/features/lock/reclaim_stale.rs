use crate::domain::{LockDecision, LockRecord};

/// Nanoseconds in a second, spelled out so the time arithmetic below reads.
const NANOS_PER_SECOND: i64 = 1_000_000_000;

// vhco:usecase lock.reclaim_stale(record: LockRecord, now_unix_ns: i64, ttl_seconds: i64, live_pids: Vec<u32>, hostname: String) -> LockDecision
// vhco:label Decide whether a held lock can be taken
// vhco:about Judges a lock someone else holds. v0.3.2 could not: its lock file was empty, so a build killed mid-store left a lock nothing could ever reclaim and that key became permanently unstorable.
// vhco:example record={pid:424242,created_unix_ns:1000,hostname:"here"} now_unix_ns=2000 ttl_seconds=900 live_pids=[1,2,3] hostname="here" => "Reclaim"
pub fn reclaim_stale(
    record: &LockRecord,
    now_unix_ns: i64,
    ttl_seconds: i64,
    live_pids: &[u32],
    hostname: &str,
) -> LockDecision {
    // vhco:todo expire-by-age-first -- a lock older than its time-to-live is reclaimed regardless of who appears to own it. This is checked BEFORE the pid, because pids are recycled: a long-dead build's pid can be reused by an unrelated live process, which would otherwise make its lock immortal
    // vhco:step age now - created -- compare against the ttl in nanoseconds
    let age_ns = now_unix_ns.saturating_sub(record.created_unix_ns);
    if age_ns > ttl_seconds.saturating_mul(NANOS_PER_SECOND) {
        return LockDecision::Reclaim;
    }

    // vhco:todo respect-foreign-hosts -- a cache on a shared mount can hold locks taken by other machines. A local pid list says nothing about a process elsewhere, so a foreign lock is left alone and expires only by age
    // vhco:step host compare -- only a lock taken on THIS machine can be judged by this machine's process table
    // vhco:error foreign-host-lock -- the lock names another hostname => LockDecision::Wait returns until the ttl expires
    if record.hostname != hostname {
        return LockDecision::Wait;
    }

    // vhco:todo reclaim-when-the-owner-is-gone -- a lock whose owning process no longer exists was abandoned, most often by a kill or a crash between taking it and releasing it. Reclaiming it is what stops one interrupted build from permanently blocking a key
    // vhco:step liveness live_pids.contains -- the owner is gone => the lock is ours to take
    if !live_pids.contains(&record.pid) {
        return LockDecision::Reclaim;
    }

    // vhco:step wait return -- a live owner within its ttl genuinely holds the lock
    LockDecision::Wait
}
