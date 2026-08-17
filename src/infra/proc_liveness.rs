use crate::features::roots::ProcessLiveness;

// vhco:infra ProcLiveness -- whether a process still exists
// vhco:about Uses `kill(pid, 0)`, which sends no signal and only reports whether the process is addressable. This is how an abandoned lock or GC root is told apart from a live one.
// vhco:file read /proc to enumerate live process ids
pub struct ProcLiveness;

impl ProcessLiveness for ProcLiveness {
    fn is_alive(&self, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        // Signal 0 performs the permission and existence checks without
        // delivering anything. A live process owned by another user returns
        // EPERM rather than ESRCH — still alive, so it counts.
        let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
        if result == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    fn live_pids(&self) -> Vec<u32> {
        // Enumerating /proc is cheaper than one kill(2) per candidate when the
        // caller is about to test many roots at once, which is the GC case.
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .collect()
    }
}
