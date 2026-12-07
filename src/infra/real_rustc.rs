use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

// vhco:infra RealRustc -- executes the compiler the wrapper stands in front of
// vhco:arg forward every rustc argument unchanged
// vhco:about stdout, stderr and the exit code are forwarded exactly, because Cargo parses all three. Any alteration breaks the build.
pub struct RealRustc;

impl RealRustc {
    pub fn run(&self, rustc: &Path, args: &[String]) -> std::io::Result<i32> {
        let status = Command::new(rustc).args(args).status()?;
        Ok(status.code().unwrap_or(-1))
    }

    /// Run rustc with its stderr copied to ours line by line as it arrives, and also captured:
    /// every line except rustc's artifact notifications, without the line end. The capture is
    /// `None` if a line is not UTF-8 or stderr could not be read to the end (PROP-2026-0012
    /// API-02). With `forward == false` nothing is copied (verify's second compile).
    pub fn run_captured(
        &self,
        rustc: &Path,
        args: &[String],
        forward: bool,
    ) -> std::io::Result<(i32, Option<Vec<String>>)> {
        let mut child = Command::new(rustc)
            .args(args)
            .stderr(Stdio::piped())
            .spawn()?;
        let mut captured = Some(Vec::new());
        if let Some(pipe) = child.stderr.take() {
            let mut reader = BufReader::new(pipe);
            let mut out = std::io::stderr().lock();
            let mut line = Vec::new();
            loop {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => {
                        captured = None;
                        break;
                    }
                }
                if forward {
                    // Cargo may have stopped reading; the compile goes on regardless.
                    let _ = out.write_all(&line).and_then(|()| out.flush());
                }
                let Some(lines) = captured.as_mut() else {
                    continue;
                };
                match std::str::from_utf8(&line) {
                    Ok(text) => {
                        let text = text.strip_suffix('\n').unwrap_or(text);
                        let text = text.strip_suffix('\r').unwrap_or(text);
                        if !is_artifact_notification(text) {
                            lines.push(text.to_string());
                        }
                    }
                    Err(_) => captured = None,
                }
            }
        }
        let status = child.wait()?;
        Ok((status.code().unwrap_or(-1), captured))
    }
}

/// rustc's `{"$message_type":"artifact",…}` line: Cargo's signal that an output is written.
/// A hit restores the outputs before exiting, so it is not replayed.
fn is_artifact_notification(line: &str) -> bool {
    line.starts_with("{\"$message_type\":\"artifact\"")
}

#[cfg(test)]
mod tests {
    use super::is_artifact_notification;

    #[test]
    fn only_artifact_notifications_are_left_out() {
        assert!(is_artifact_notification(
            r#"{"$message_type":"artifact","artifact":"/t/libx.rmeta","emit":"metadata"}"#
        ));
        assert!(!is_artifact_notification(
            r#"{"$message_type":"diagnostic","message":"unused variable: `x`"}"#
        ));
        assert!(!is_artifact_notification("warning: unused variable: `x`"));
    }
}
