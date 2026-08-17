use crate::domain::{CargoMessage, ObserveError};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

// vhco:infra CargoRunner -- runs a real cargo build and streams its JSON message output
// vhco:arg forward the user's cargo arguments unchanged
// vhco:env read CARGO to locate the cargo binary
// vhco:net cargo may fetch crates from the registry during the build
pub struct CargoRunner;

impl CargoRunner {
    /// Run `cargo build` in `dir`, streaming artifact messages.
    ///
    /// The observer is inert by contract: stderr and the exit code are forwarded
    /// untouched, so running under the observer is indistinguishable from running
    /// cargo directly apart from the report printed afterwards.
    pub fn run(
        &self,
        dir: &Path,
        extra_args: &[String],
    ) -> Result<(Vec<CargoMessage>, i32), ObserveError> {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());

        let mut command = Command::new(cargo);
        command
            .current_dir(dir)
            .arg("build")
            .arg("--message-format=json-render-diagnostics")
            .args(extra_args)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());

        let mut child = command
            .spawn()
            .map_err(|e| ObserveError::CargoUnavailable(e.to_string()))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ObserveError::CargoUnavailable("no stdout".into()))?;

        let mut messages = Vec::new();
        for line in BufReader::new(stdout).lines() {
            let line = line.map_err(|e| ObserveError::Io(e.to_string()))?;
            if line.trim().is_empty() {
                continue;
            }
            // Unknown message kinds and unknown fields deserialize away harmlessly.
            if let Ok(message) = serde_json::from_str::<CargoMessage>(&line) {
                messages.push(message);
            }
        }

        let status = child
            .wait()
            .map_err(|e| ObserveError::CargoUnavailable(e.to_string()))?;

        Ok((messages, status.code().unwrap_or(-1)))
    }
}
