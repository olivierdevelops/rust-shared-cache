use crate::features::roots::ProcessLiveness;

// vhco:infra ProcLiveness -- whether a process still exists
// vhco:about Uses `kill(pid, 0)`, which sends no signal and only reports whether the process is addressable. This is how an abandoned lock or GC root is told apart from a live one.
// vhco:file ask the operating system whether a process id is live (kill(pid, 0) on Unix); no /proc listing since v0.7.0
pub struct ProcLiveness;

impl ProcessLiveness for ProcLiveness {
    fn is_alive(&self, pid: u32) -> bool {
        crate::infra::platform::is_alive(pid)
    }
}
