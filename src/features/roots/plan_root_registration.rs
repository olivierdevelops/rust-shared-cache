use crate::domain::GcRoot;

// vhco:usecase roots.plan_root_registration(pid: u32, key: String, now_unix_ns: i64) -> GcRoot
// vhco:label Register a build as a reader of an entry
// vhco:about Builds the declaration a restoring build leaves behind so collection cannot remove the entry out from under it.
// vhco:example pid=99 key="abc123" now_unix_ns=5 => { "pid": 99, "key": "abc123", "created_unix_ns": 5 }
pub fn plan_root_registration(pid: u32, key: &str, now_unix_ns: i64) -> GcRoot {
    // vhco:todo name-the-owner-and-the-entry -- a root records WHICH process is reading WHICH entry, because both halves are needed later: the key says what to spare, and the pid is how a root left by a killed build is recognised as abandoned rather than honoured forever
    // vhco:step build GcRoot -- the declaration written before the restore begins and removed when it completes
    GcRoot {
        pid,
        key: key.to_string(),
        created_unix_ns: now_unix_ns,
    }
}
