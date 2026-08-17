use crate::features::observe::Clock;

// vhco:infra SystemClock -- reads wall-clock time
// vhco:env read the system clock
pub struct SystemClock;

impl SystemClock {
    /// Wall-clock seconds, for callers that are not going through the port.
    pub fn now_unix_public(&self) -> i64 {
        <Self as Clock>::now_unix(self)
    }
}

impl Clock for SystemClock {
    fn now_unix(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}
